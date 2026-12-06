mod admin;
mod body;
mod config;
mod console;
mod drive;
mod error;
mod limit;
mod s3;
mod sigv4;
mod state;
mod storage;
mod util;

use std::{net::SocketAddr, str::FromStr, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, header},
    response::Response,
    routing::get,
};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use tower::ServiceExt;
use tower_http::{
    cors::{Any, CorsLayer},
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

use crate::{config::Config, drive::Drive, state::AppState, storage::Storage};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "gdrive_s3=info,tower_http=warn".into()),
        )
        .init();

    let cfg = Config::from_env()?;
    if let Some(path) = cfg.database_url.strip_prefix("sqlite://")
        && let Some(dir) = std::path::Path::new(path.split('?').next().unwrap_or(path)).parent()
    {
        std::fs::create_dir_all(dir).ok();
    }
    let options = SqliteConnectOptions::from_str(&cfg.database_url)?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(10));
    let db = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;

    let drive = Arc::new(Drive::new(None, cfg.local_store_dir.clone()));
    let storage = Arc::new(Storage::new(db.clone(), drive.clone()));
    let state = AppState {
        cfg: Arc::new(cfg.clone()),
        storage: storage.clone(),
        limiter: Arc::new(limit::Limiter::default()),
    };
    drive.set_creds(state.oauth_creds().await).await;

    let taken: Option<(String,)> =
        sqlx::query_as("SELECT id FROM users WHERE email = ? AND id != 'admin'")
            .bind(&cfg.admin_email)
            .fetch_optional(&db)
            .await?;
    if taken.is_some() {
        anyhow::bail!(
            "ADMIN_EMAIL {} already belongs to a registered user; pick another address",
            cfg.admin_email
        );
    }
    let previous: Option<(String,)> =
        sqlx::query_as("SELECT password_hash FROM users WHERE id = 'admin'")
            .fetch_optional(&db)
            .await?;
    // A new ADMIN_PASSWORD signs the admin out everywhere, like a password change in the console.
    let password_changed = previous
        .is_some_and(|(hash,)| !util::verify_password(&cfg.admin_password, &hash));
    let admin_hash = util::hash_password(&cfg.admin_password)?;
    sqlx::query(
        "INSERT INTO users (id, email, name, password_hash, role, disabled, created_at)
         VALUES ('admin', ?, 'Platform Admin', ?, 'admin', 0, ?)
         ON CONFLICT (id) DO UPDATE SET
             email = excluded.email,
             password_hash = excluded.password_hash,
             role = 'admin',
             disabled = 0,
             session_epoch = session_epoch + ?",
    )
    .bind(&cfg.admin_email)
    .bind(&admin_hash)
    .bind(util::now())
    .bind(i64::from(password_changed))
    .execute(&db)
    .await?;

    if let (Some(ak), Some(sk)) = (&cfg.root_access_key, &cfg.root_secret_key) {
        sqlx::query(
            "INSERT INTO access_keys (access_key, secret_key, name, user_id, created_at) VALUES (?, ?, 'root (env)', 'admin', ?)
             ON CONFLICT (access_key) DO UPDATE SET secret_key = excluded.secret_key",
        )
        .bind(ak)
        .bind(sk)
        .bind(util::now())
        .execute(&db)
        .await?;
    }

    let refresher = storage.clone();
    tokio::spawn(async move {
        loop {
            refresher.refresh_all_quotas().await;
            tokio::time::sleep(Duration::from_secs(600)).await;
        }
    });

    let gc = storage.clone();
    tokio::spawn(async move {
        loop {
            gc.run_gc().await;
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });

    let s3_app = Router::new()
        .fallback(s3::handle)
        .layer(DefaultBodyLimit::disable())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any)
                .expose_headers([header::ETAG, header::CONTENT_LENGTH, header::CONTENT_RANGE]),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());

    let console_app = Router::new()
        .nest(
            &format!("{}/api", console::PREFIX),
            admin::router(state.clone()),
        )
        .fallback_service(get(console::serve))
        .layer(DefaultBodyLimit::disable())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());

    let app = Router::new()
        .fallback(dispatch)
        .with_state(Apps {
            state,
            s3: s3_app,
            console: console_app,
        });

    let listener = tokio::net::TcpListener::bind(&cfg.listen).await?;
    tracing::info!("listening on {}", cfg.listen);
    tracing::info!("console at {}", cfg.console_url());
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

#[derive(Clone)]
struct Apps {
    state: AppState,
    s3: Router,
    console: Router,
}

/// Sends console paths (`/_` and below) to the console and everything else to the S3 API.
/// Virtual-hosted-style requests always go to S3, since their path is an object key that may
/// itself start with `/_`.
async fn dispatch(State(apps): State<Apps>, req: Request) -> Response {
    let path = req.uri().path();
    let is_console = (path == console::PREFIX
        || path
            .strip_prefix(console::PREFIX)
            .is_some_and(|rest| rest.starts_with('/')))
        && s3::vhost_bucket(&apps.state, req.headers()).is_none();
    let app = if is_console { apps.console } else { apps.s3 };
    app.oneshot(req).await.unwrap_or_else(|never| match never {})
}
