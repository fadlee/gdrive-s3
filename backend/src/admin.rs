use std::{collections::BTreeMap, net::SocketAddr, sync::LazyLock};

use axum::{
    Extension, Json, Router,
    body::Body,
    extract::{ConnectInfo, Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, patch, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    body,
    drive::Account,
    error::S3Error,
    limit::client_ip,
    state::AppState,
    storage::NewObject,
    util::{
        constant_eq, hash_password, hash_password_async, hmac_sha256, now, random_access_key,
        random_token, valid_email, verify_password_async,
    },
};

const SESSION_TTL: i64 = 7 * 24 * 3600;
const OAUTH_COOKIE: &str = "gds3_oauth";
const LOGIN_WINDOW: i64 = 15 * 60;

// Verified against when the email is unknown, so a miss costs as much time as a wrong password.
static DUMMY_HASH: LazyLock<String> =
    LazyLock::new(|| hash_password("not-a-real-password").unwrap_or_default());

#[derive(Clone, Debug, sqlx::FromRow, Serialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub role: String,
    pub disabled: bool,
    pub created_at: i64,
    #[serde(skip_serializing)]
    pub session_epoch: i64,
}

pub struct ApiError(StatusCode, String);

type ApiResult<T> = Result<T, ApiError>;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<S3Error> for ApiError {
    fn from(e: S3Error) -> Self {
        ApiError(e.status, e.message)
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!("database error: {e}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError(StatusCode::BAD_GATEWAY, format!("{e:#}"))
    }
}

fn bad_request(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}

fn forbidden(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::FORBIDDEN, msg.into())
}

fn sign(state: &AppState, payload: &str) -> String {
    hex::encode(hmac_sha256(
        state.cfg.app_secret.as_bytes(),
        payload.as_bytes(),
    ))
}

fn issue_token(state: &AppState, purpose: &str, user_id: &str, ttl: i64) -> String {
    let payload = format!("{purpose}.{user_id}.{}.{}", now() + ttl, random_token(12));
    format!("{payload}.{}", sign(state, &payload))
}

// Epoch 0 keeps the plain "session" purpose so tokens issued before epochs existed stay valid.
fn session_purpose(epoch: i64) -> String {
    if epoch == 0 {
        "session".into()
    } else {
        format!("session-{epoch}")
    }
}

fn issue_session(state: &AppState, user: &User) -> String {
    issue_token(state, &session_purpose(user.session_epoch), &user.id, SESSION_TTL)
}

fn check_token(state: &AppState, purpose: &str, token: &str) -> Option<String> {
    verify_token(state, token)
        .filter(|(p, _)| p == purpose)
        .map(|(_, user_id)| user_id)
}

/// Returns the purpose and user of a correctly signed, unexpired token.
fn verify_token(state: &AppState, token: &str) -> Option<(String, String)> {
    let (payload, sig) = token.rsplit_once('.')?;
    let mut fields = payload.split('.');
    let p = fields.next()?;
    let user_id = fields.next()?;
    let exp = fields.next()?.parse::<i64>().ok()?;
    let _nonce = fields.next()?;
    if fields.next().is_some() {
        return None;
    }
    if !user_id.is_empty()
        && exp > now()
        && constant_eq(sign(state, payload).as_bytes(), sig.as_bytes())
    {
        Some((p.to_string(), user_id.to_string()))
    } else {
        None
    }
}

pub async fn require_session(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    let from_header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string);
    let Some((purpose, user_id)) = from_header
        .and_then(|t| verify_token(&state, &t))
        .filter(|(p, _)| p.starts_with("session"))
    else {
        return ApiError(StatusCode::UNAUTHORIZED, "login required".into()).into_response();
    };
    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&user_id)
        .fetch_optional(&state.storage.db)
        .await;
    match user {
        Ok(Some(u)) if u.disabled => {
            ApiError(StatusCode::FORBIDDEN, "Your account has been disabled.".into()).into_response()
        }
        Ok(Some(u)) if purpose != session_purpose(u.session_epoch) => {
            ApiError(StatusCode::UNAUTHORIZED, "login required".into()).into_response()
        }
        Ok(Some(u)) => {
            req.extensions_mut().insert(u);
            next.run(req).await
        }
        Ok(None) => ApiError(StatusCode::UNAUTHORIZED, "login required".into()).into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}

pub async fn require_admin(req: Request, next: Next) -> Response {
    match req.extensions().get::<User>() {
        Some(u) if u.role == "admin" => next.run(req).await,
        _ => forbidden("Admin access required").into_response(),
    }
}

pub fn router(state: AppState) -> Router<AppState> {
    let admin_routes = Router::new()
        .route("/admin/stats", get(admin_stats))
        .route("/admin/users", get(admin_list_users))
        .route("/admin/users/{id}", patch(admin_update_user))
        .route_layer(axum::middleware::from_fn(require_admin));

    let protected = Router::new()
        .route("/auth/me", get(me))
        .route("/auth/password", patch(change_password))
        .route("/stats", get(stats))
        .route("/accounts", get(list_accounts))
        .route("/accounts/oauth", post(start_oauth))
        .route("/accounts/local", post(add_local_account))
        .route(
            "/accounts/{id}",
            patch(update_account).delete(delete_account),
        )
        .route("/accounts/{id}/refresh", post(refresh_account))
        .route("/settings", get(get_settings).put(put_settings))
        .route("/buckets", get(list_buckets).post(create_bucket))
        .route("/buckets/{bucket}", delete(delete_bucket))
        .route(
            "/buckets/{bucket}/objects",
            get(list_objects).post(upload_object).delete(delete_object),
        )
        .route("/buckets/{bucket}/download-link", post(download_link))
        .route("/keys", get(list_keys).post(create_key))
        .route("/keys/{key}", delete(delete_key))
        .merge(admin_routes)
        .route_layer(axum::middleware::from_fn_with_state(state, require_session));

    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/register", post(register))
        .route("/oauth/callback", get(oauth_callback))
        .route("/buckets/{bucket}/download", get(download_object))
        .merge(protected)
}

#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: String,
}

fn too_many_attempts() -> ApiError {
    ApiError(
        StatusCode::TOO_MANY_REQUESTS,
        "Too many attempts. Wait a few minutes and try again.".into(),
    )
}

async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> ApiResult<Json<Value>> {
    let email = body.email.trim().to_ascii_lowercase();
    if email.is_empty() || body.password.is_empty() || body.password.len() > 1024 {
        return Err(bad_request("Email and password are required"));
    }
    let ip = client_ip(&headers, peer);
    // The per-account cap holds even if an attacker rotates addresses.
    let keys = [
        (format!("login:{ip}:{email}"), 10),
        (format!("login-ip:{ip}"), 50),
        (format!("login-email:{email}"), 30),
    ];
    if keys.iter().any(|(k, max)| state.limiter.blocked(k, *max)) {
        return Err(too_many_attempts());
    }
    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&state.storage.db)
        .await?;
    let hash = user
        .as_ref()
        .map(|u| u.password_hash.clone())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| DUMMY_HASH.clone());
    let valid = verify_password_async(body.password, hash).await && user.is_some();
    let Some(user) = user.filter(|_| valid) else {
        for (k, _) in &keys {
            state.limiter.hit(k, LOGIN_WINDOW);
        }
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Invalid email or password".into(),
        ));
    };
    state.limiter.clear(&keys[0].0);
    if user.disabled {
        return Err(forbidden("Your account has been disabled."));
    }
    Ok(Json(json!({
        "token": issue_session(&state, &user),
        "expires_in": SESSION_TTL,
        "user": user,
    })))
}

#[derive(Deserialize)]
struct RegisterBody {
    email: String,
    password: String,
    name: Option<String>,
}

async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<RegisterBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if !state.cfg.allow_registration {
        return Err(forbidden("Registration is closed on this server"));
    }
    let limit_key = format!("register:{}", client_ip(&headers, peer));
    if state.limiter.blocked(&limit_key, 5) {
        return Err(too_many_attempts());
    }
    let email = body.email.trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return Err(bad_request("Enter a valid email address"));
    }
    if body.password.len() < 8 || body.password.len() > 128 {
        return Err(bad_request("Password must be between 8 and 128 characters"));
    }
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| email.split('@').next().unwrap_or("User").to_string());
    if name.len() > 80 {
        return Err(bad_request("Name is too long"));
    }

    let existing: Option<(String,)> = sqlx::query_as("SELECT id FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&state.storage.db)
        .await?;
    if existing.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "An account with this email already exists".into(),
        ));
    }

    let id = uuid::Uuid::new_v4().simple().to_string();
    let password_hash = hash_password_async(body.password)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let created_at = now();
    let inserted = sqlx::query(
        "INSERT INTO users (id, email, name, password_hash, role, disabled, created_at)
         VALUES (?, ?, ?, ?, 'user', 0, ?) ON CONFLICT (email) DO NOTHING",
    )
    .bind(&id)
    .bind(&email)
    .bind(&name)
    .bind(&password_hash)
    .bind(created_at)
    .execute(&state.storage.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "An account with this email already exists".into(),
        ));
    }
    state.limiter.hit(&limit_key, 3600);

    let user = User {
        id: id.clone(),
        email,
        name,
        password_hash,
        role: "user".into(),
        disabled: false,
        created_at,
        session_epoch: 0,
    };
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "token": issue_session(&state, &user),
            "expires_in": SESSION_TTL,
            "user": user,
        })),
    ))
}

async fn me(Extension(user): Extension<User>) -> Json<User> {
    Json(user)
}

#[derive(Deserialize)]
struct ChangePasswordBody {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Json(body): Json<ChangePasswordBody>,
) -> ApiResult<Json<Value>> {
    if user.id == "admin" {
        return Err(bad_request(
            "Admin password is managed by ADMIN_PASSWORD on the server",
        ));
    }
    let limit_key = format!("password:{}", user.id);
    if state.limiter.blocked(&limit_key, 10) {
        return Err(too_many_attempts());
    }
    if body.current_password.len() > 1024
        || !verify_password_async(body.current_password, user.password_hash.clone()).await
    {
        state.limiter.hit(&limit_key, LOGIN_WINDOW);
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Current password is incorrect".into(),
        ));
    }
    if body.new_password.len() < 8 || body.new_password.len() > 128 {
        return Err(bad_request(
            "New password must be between 8 and 128 characters",
        ));
    }
    let new_hash = hash_password_async(body.new_password)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (session_epoch,): (i64,) = sqlx::query_as(
        "UPDATE users SET password_hash = ?, session_epoch = session_epoch + 1 WHERE id = ? RETURNING session_epoch",
    )
    .bind(&new_hash)
    .bind(&user.id)
    .fetch_one(&state.storage.db)
    .await?;
    state.limiter.clear(&limit_key);
    let user = User {
        session_epoch,
        ..user
    };
    Ok(Json(json!({
        "token": issue_session(&state, &user),
        "expires_in": SESSION_TTL,
    })))
}

async fn stats(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
) -> ApiResult<Json<Value>> {
    let db = &state.storage.db;
    let (buckets,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM buckets WHERE user_id = ?")
        .bind(&user.id)
        .fetch_one(db)
        .await?;
    let (objects, bytes): (i64, Option<i64>) = sqlx::query_as(
        "SELECT COUNT(*), SUM(o.size)
         FROM objects o
         JOIN buckets b ON b.name = o.bucket
         WHERE b.user_id = ?",
    )
    .bind(&user.id)
    .fetch_one(db)
    .await?;
    let accounts = state.storage.user_accounts(&user.id).await?;
    let total: i64 = accounts.iter().filter_map(|a| a.quota_total).sum();
    let used: i64 = accounts.iter().map(|a| a.quota_used).sum();
    let unlimited = accounts.iter().any(|a| a.quota_total.is_none());
    Ok(Json(json!({
        "buckets": buckets,
        "objects": objects,
        "stored_bytes": bytes.unwrap_or(0),
        "accounts": accounts.len(),
        "accounts_enabled": accounts.iter().filter(|a| a.enabled).count(),
        "accounts_with_errors": accounts.iter().filter(|a| a.last_error.is_some()).count(),
        "capacity_bytes": total,
        "used_bytes": used,
        "unlimited": unlimited,
    })))
}

async fn account_json(state: &AppState, a: &Account) -> ApiResult<Value> {
    let (chunks, stored) = state.storage.stored_on_account(&a.id).await?;
    Ok(json!({
        "id": a.id,
        "kind": a.kind,
        "email": a.email,
        "quota_total": a.quota_total,
        "quota_used": a.quota_used,
        "enabled": a.enabled,
        "last_error": a.last_error,
        "quota_checked_at": a.quota_checked_at,
        "created_at": a.created_at,
        "stored_bytes": stored,
        "stored_chunks": chunks,
    }))
}

async fn list_accounts(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
) -> ApiResult<Json<Value>> {
    let mut out = Vec::new();
    for a in state.storage.user_accounts(&user.id).await? {
        out.push(account_json(&state, &a).await?);
    }
    Ok(Json(Value::Array(out)))
}

fn oauth_cookie(state: &AppState, value: &str, max_age: i64) -> HeaderValue {
    let secure = if state.cfg.secure_cookies() { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{OAUTH_COOKIE}={value}; Path={prefix}/api/oauth; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}",
        prefix = crate::console::PREFIX
    ))
    .expect("cookie value is ascii")
}

async fn start_oauth(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
) -> ApiResult<Response> {
    let creds = state.oauth_creds().await;
    if creds.is_none() {
        return Err(bad_request(if user.role == "admin" {
            "Set the Google OAuth client ID and secret in Settings first"
        } else {
            "Google Drive integration has not been configured by the platform administrator yet"
        }));
    }
    state.storage.drive.set_creds(creds).await;
    let oauth_state = issue_token(&state, "oauth", &user.id, 15 * 60);
    let url = state
        .storage
        .drive
        .auth_url(&state.cfg.oauth_redirect_uri(), &oauth_state)
        .await?;
    // Ties the callback to the browser that started the flow, so a consent link crafted by
    // someone else can't attach the victim's Drive to the attacker's account.
    let mut resp = Json(json!({ "url": url })).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        oauth_cookie(&state, &crate::util::sha256_hex(oauth_state.as_bytes()), 15 * 60),
    );
    Ok(resp)
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

#[derive(Deserialize)]
struct OAuthCallback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn oauth_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<OAuthCallback>,
) -> Response {
    let mut resp = oauth_callback_inner(&state, &headers, q).await;
    resp.headers_mut()
        .insert(header::SET_COOKIE, oauth_cookie(&state, "", 0));
    resp
}

async fn oauth_callback_inner(state: &AppState, headers: &HeaderMap, q: OAuthCallback) -> Response {
    let fail = |msg: String| {
        Redirect::to(&format!(
            "{}/accounts?error={}",
            crate::console::PREFIX,
            urlencoding::encode(&msg)
        )).into_response()
    };
    if let Some(err) = q.error {
        return fail(err);
    }
    let (Some(code), Some(st)) = (q.code, q.state) else {
        return fail("missing code".into());
    };
    let bound = cookie(headers, OAUTH_COOKIE).is_some_and(|c| {
        constant_eq(
            c.as_bytes(),
            crate::util::sha256_hex(st.as_bytes()).as_bytes(),
        )
    });
    let Some(user_id) = check_token(state, "oauth", &st).filter(|_| bound) else {
        return fail("the sign-in link expired or was opened in another browser, try again".into());
    };
    let result: anyhow::Result<String> = async {
        let user_active: Option<(bool,)> =
            sqlx::query_as("SELECT disabled FROM users WHERE id = ?")
                .bind(&user_id)
                .fetch_optional(&state.storage.db)
                .await?;
        match user_active {
            Some((false,)) => {}
            _ => anyhow::bail!("user account is missing or disabled"),
        }

        let drive = &state.storage.drive;
        let granted = drive
            .exchange_code(&code, &state.cfg.oauth_redirect_uri())
            .await?;
        let existing: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM accounts WHERE user_id = ? AND kind = 'google' AND email = ?",
        )
        .bind(&user_id)
        .bind(&granted.email)
        .fetch_optional(&state.storage.db)
        .await?;
        if let Some((id,)) = existing {
            sqlx::query("UPDATE accounts SET refresh_token = ?, last_error = NULL WHERE id = ?")
                .bind(&granted.refresh_token)
                .bind(&id)
                .execute(&state.storage.db)
                .await?;
            return Ok(granted.email);
        }
        let mut account = Account {
            id: uuid::Uuid::new_v4().simple().to_string(),
            user_id: user_id.clone(),
            kind: "google".into(),
            email: granted.email.clone(),
            refresh_token: granted.refresh_token,
            folder_id: String::new(),
            quota_total: None,
            quota_used: 0,
            enabled: true,
            last_error: None,
            quota_checked_at: 0,
            created_at: now(),
        };
        account.folder_id = drive.create_root_folder(&account).await?;
        let quota = drive.quota(&account).await?;
        sqlx::query(
            "INSERT INTO accounts (id, user_id, kind, email, refresh_token, folder_id, quota_total, quota_used, enabled, quota_checked_at, created_at)
             VALUES (?, ?, 'google', ?, ?, ?, ?, ?, 1, ?, ?)",
        )
        .bind(&account.id)
        .bind(&account.user_id)
        .bind(&account.email)
        .bind(&account.refresh_token)
        .bind(&account.folder_id)
        .bind(quota.total)
        .bind(quota.used)
        .bind(now())
        .bind(account.created_at)
        .execute(&state.storage.db)
        .await?;
        Ok(granted.email)
    }
    .await;
    match result {
        Ok(email) => Redirect::to(&format!(
            "{}/accounts?connected={}",
            crate::console::PREFIX,
            urlencoding::encode(&email)
        ))
        .into_response(),
        Err(e) => {
            tracing::error!("oauth callback failed: {e:#}");
            fail(format!("{e:#}"))
        }
    }
}

#[derive(Deserialize)]
struct LocalAccountBody {
    name: String,
    quota_bytes: i64,
}

async fn add_local_account(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Json(body): Json<LocalAccountBody>,
) -> ApiResult<Json<Value>> {
    // They live on the server's own disk, so only the operator may create them.
    if user.role != "admin" {
        return Err(forbidden("Only the platform administrator can add local test accounts"));
    }
    if !state.storage.drive.local_enabled() {
        return Err(bad_request(
            "Local test accounts need LOCAL_STORE_DIR to be set",
        ));
    }
    if body.quota_bytes <= 0 {
        return Err(bad_request("quota must be positive"));
    }
    let mut account = Account {
        id: uuid::Uuid::new_v4().simple().to_string(),
        user_id: user.id.clone(),
        kind: "local".into(),
        email: body.name.trim().to_string(),
        refresh_token: String::new(),
        folder_id: String::new(),
        quota_total: Some(body.quota_bytes),
        quota_used: 0,
        enabled: true,
        last_error: None,
        quota_checked_at: now(),
        created_at: now(),
    };
    account.folder_id = state.storage.drive.create_root_folder(&account).await?;
    sqlx::query(
        "INSERT INTO accounts (id, user_id, kind, email, folder_id, quota_total, quota_used, enabled, quota_checked_at, created_at)
         VALUES (?, ?, 'local', ?, ?, ?, 0, 1, ?, ?)",
    )
    .bind(&account.id)
    .bind(&account.user_id)
    .bind(&account.email)
    .bind(&account.folder_id)
    .bind(account.quota_total)
    .bind(account.quota_checked_at)
    .bind(account.created_at)
    .execute(&state.storage.db)
    .await?;
    Ok(Json(account_json(&state, &account).await?))
}

async fn find_account(state: &AppState, user_id: &str, id: &str) -> ApiResult<Account> {
    sqlx::query_as::<_, Account>("SELECT * FROM accounts WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(&state.storage.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "account not found".into()))
}

#[derive(Deserialize)]
struct AccountPatch {
    enabled: Option<bool>,
}

async fn update_account(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
    Json(body): Json<AccountPatch>,
) -> ApiResult<Json<Value>> {
    find_account(&state, &user.id, &id).await?;
    if let Some(enabled) = body.enabled {
        sqlx::query("UPDATE accounts SET enabled = ? WHERE id = ? AND user_id = ?")
            .bind(enabled)
            .bind(&id)
            .bind(&user.id)
            .execute(&state.storage.db)
            .await?;
    }
    let account = find_account(&state, &user.id, &id).await?;
    Ok(Json(account_json(&state, &account).await?))
}

async fn refresh_account(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let account = find_account(&state, &user.id, &id).await?;
    state.storage.refresh_quota(&account).await;
    let account = find_account(&state, &user.id, &id).await?;
    Ok(Json(account_json(&state, &account).await?))
}

async fn delete_account(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    find_account(&state, &user.id, &id).await?;
    let (chunks, stored) = state.storage.stored_on_account(&id).await?;
    if chunks > 0 || stored > 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "This account still holds object data. Disable it and delete those objects first."
                .into(),
        ));
    }
    sqlx::query("DELETE FROM accounts WHERE id = ? AND user_id = ?")
        .bind(&id)
        .bind(&user.id)
        .execute(&state.storage.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_settings(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
) -> ApiResult<Json<Value>> {
    let oauth_configured = state.oauth_creds().await.is_some();
    if user.role == "admin" {
        let client_id = match &state.cfg.google_client_id {
            Some(v) => Some(v.clone()),
            None => state.setting("google_client_id").await,
        };
        let secret_set = state.cfg.google_client_secret.is_some()
            || state.setting("google_client_secret").await.is_some();
        Ok(Json(json!({
            "oauth_configured": oauth_configured,
            "google_client_id": client_id,
            "google_client_secret_set": secret_set,
            "managed_by_env": state.cfg.google_client_id.is_some(),
            "redirect_uri": state.cfg.oauth_redirect_uri(),
            "s3_endpoint": state.cfg.s3_public_url,
            "region": state.cfg.region,
            "local_store_enabled": state.storage.drive.local_enabled(),
        })))
    } else {
        Ok(Json(json!({
            "oauth_configured": oauth_configured,
            "google_client_id": Value::Null,
            "google_client_secret_set": false,
            "managed_by_env": false,
            "redirect_uri": Value::Null,
            "s3_endpoint": state.cfg.s3_public_url,
            "region": state.cfg.region,
            "local_store_enabled": false,
        })))
    }
}

#[derive(Deserialize)]
struct SettingsBody {
    google_client_id: Option<String>,
    google_client_secret: Option<String>,
}

async fn put_settings(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Json(body): Json<SettingsBody>,
) -> ApiResult<Json<Value>> {
    if user.role != "admin" {
        return Err(forbidden(
            "Only the platform administrator can update OAuth settings",
        ));
    }
    if state.cfg.google_client_id.is_some() {
        return Err(bad_request(
            "OAuth credentials are managed by environment variables",
        ));
    }
    for (key, value) in [
        ("google_client_id", body.google_client_id),
        ("google_client_secret", body.google_client_secret),
    ] {
        if let Some(v) = value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
                .bind(key)
                .bind(v)
                .execute(&state.storage.db)
                .await?;
        }
    }
    state
        .storage
        .drive
        .set_creds(state.oauth_creds().await)
        .await;
    get_settings(State(state), Extension(user)).await
}

async fn list_buckets(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
) -> ApiResult<Json<Value>> {
    let rows: Vec<(String, i64, i64, Option<i64>)> = sqlx::query_as(
        "SELECT b.name, b.created_at, COUNT(o.id), SUM(o.size)
         FROM buckets b
         LEFT JOIN objects o ON o.bucket = b.name
         WHERE b.user_id = ?
         GROUP BY b.name
         ORDER BY b.name",
    )
    .bind(&user.id)
    .fetch_all(&state.storage.db)
    .await?;
    Ok(Json(Value::Array(
        rows.into_iter()
            .map(|(name, created_at, objects, size)| {
                json!({ "name": name, "created_at": created_at, "objects": objects, "size": size.unwrap_or(0) })
            })
            .collect(),
    )))
}

#[derive(Deserialize)]
struct BucketBody {
    name: String,
}

async fn create_bucket(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Json(body): Json<BucketBody>,
) -> ApiResult<StatusCode> {
    state
        .storage
        .create_bucket(&user.id, body.name.trim())
        .await?;
    Ok(StatusCode::CREATED)
}

async fn delete_bucket(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(bucket): Path<String>,
) -> ApiResult<StatusCode> {
    state.storage.delete_bucket(&user.id, &bucket).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ListQuery {
    prefix: Option<String>,
    after: Option<String>,
    limit: Option<usize>,
}

async fn list_objects(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(bucket): Path<String>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let prefix = q.prefix.unwrap_or_default();
    let listing = state
        .storage
        .list_objects(
            &user.id,
            &bucket,
            &prefix,
            Some("/"),
            q.after.as_deref(),
            q.limit.unwrap_or(500).min(1000),
        )
        .await?;
    let objects: Vec<Value> = listing
        .objects
        .iter()
        .map(|o| {
            json!({
                "key": o.key,
                "size": o.size,
                "etag": o.etag,
                "content_type": o.content_type,
                "last_modified": o.last_modified,
                "metadata": o.metadata_map(),
            })
        })
        .collect();
    Ok(Json(json!({
        "prefixes": listing.prefixes,
        "objects": objects,
        "truncated": listing.truncated,
        "next": listing.next_marker,
    })))
}

#[derive(Deserialize)]
struct KeyQuery {
    key: String,
}

async fn upload_object(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(bucket): Path<String>,
    Query(q): Query<KeyQuery>,
    req: Request,
) -> ApiResult<Json<Value>> {
    let len: u64 = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| {
            ApiError(
                StatusCode::LENGTH_REQUIRED,
                "Content-Length is required".into(),
            )
        })?;
    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty())
        .unwrap_or("application/octet-stream")
        .to_string();
    let stream = body::from_axum(req.into_body());
    let meta = state
        .storage
        .put_object(
            &user.id,
            &bucket,
            &q.key,
            len,
            stream,
            None,
            NewObject {
                content_type,
                metadata: BTreeMap::new(),
            },
        )
        .await?;
    Ok(Json(
        json!({ "key": meta.key, "size": meta.size, "etag": meta.etag }),
    ))
}

async fn delete_object(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(bucket): Path<String>,
    Query(q): Query<KeyQuery>,
) -> ApiResult<StatusCode> {
    state.storage.require_bucket(&user.id, &bucket).await?;
    if q.key.ends_with('/') {
        loop {
            let listing = state
                .storage
                .list_objects(&user.id, &bucket, &q.key, None, None, 1000)
                .await?;
            for o in &listing.objects {
                state
                    .storage
                    .delete_object(&user.id, &bucket, &o.key)
                    .await?;
            }
            if !listing.truncated {
                break;
            }
        }
    } else {
        state
            .storage
            .delete_object(&user.id, &bucket, &q.key)
            .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

fn download_purpose(bucket: &str, key: &str) -> String {
    format!(
        "dl-{}",
        &crate::util::sha256_hex(format!("{bucket}/{key}").as_bytes())[..32]
    )
}

async fn download_link(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(bucket): Path<String>,
    Json(q): Json<KeyQuery>,
) -> ApiResult<Json<Value>> {
    state.storage.require_bucket(&user.id, &bucket).await?;
    state.storage.head_object(&bucket, &q.key).await?;
    let token = issue_token(&state, &download_purpose(&bucket, &q.key), &user.id, 300);
    let url = format!(
        "{}/api/buckets/{}/download?key={}&token={}",
        crate::console::PREFIX,
        urlencoding::encode(&bucket),
        urlencoding::encode(&q.key),
        urlencoding::encode(&token)
    );
    Ok(Json(json!({ "url": url })))
}

#[derive(Deserialize)]
struct DownloadQuery {
    key: String,
    token: String,
}

async fn download_object(
    State(state): State<AppState>,
    Path(bucket): Path<String>,
    Query(q): Query<DownloadQuery>,
) -> ApiResult<Response> {
    let Some(user_id) = check_token(&state, &download_purpose(&bucket, &q.key), &q.token) else {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "download link expired".into(),
        ));
    };
    state.storage.require_bucket(&user_id, &bucket).await?;
    let meta = state.storage.head_object(&bucket, &q.key).await?;
    let size = meta.size as u64;
    let stream = if size == 0 {
        Box::pin(futures::stream::empty()) as crate::drive::ByteStream
    } else {
        state.storage.open(&meta, 0, size - 1).await?
    };
    let filename = q.key.rsplit('/').next().unwrap_or(&q.key);
    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        urlencoding::encode(filename)
    );
    let mut resp = Body::from_stream(stream).into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    if let Ok(v) = HeaderValue::from_str(&meta.content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    // Uploaded files share the console's origin; never let one run as a page here.
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'"),
    );
    Ok(resp)
}

async fn list_keys(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
) -> ApiResult<Json<Value>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT access_key, name, created_at FROM access_keys WHERE user_id = ? ORDER BY created_at",
    )
    .bind(&user.id)
    .fetch_all(&state.storage.db)
    .await?;
    Ok(Json(Value::Array(
        rows.into_iter()
            .map(|(access_key, name, created_at)| {
                json!({ "access_key": access_key, "name": name, "created_at": created_at })
            })
            .collect(),
    )))
}

#[derive(Deserialize)]
struct KeyBody {
    name: String,
}

async fn create_key(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Json(body): Json<KeyBody>,
) -> ApiResult<Json<Value>> {
    let access_key = random_access_key();
    let secret_key = random_token(40);
    let name = if body.name.trim().is_empty() {
        "unnamed".to_string()
    } else {
        body.name.trim().to_string()
    };
    sqlx::query(
        "INSERT INTO access_keys (access_key, secret_key, name, user_id, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&access_key)
    .bind(&secret_key)
    .bind(&name)
    .bind(&user.id)
    .bind(now())
    .execute(&state.storage.db)
    .await?;
    Ok(Json(
        json!({ "access_key": access_key, "secret_key": secret_key, "name": name }),
    ))
}

async fn delete_key(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(key): Path<String>,
) -> ApiResult<StatusCode> {
    let res = sqlx::query("DELETE FROM access_keys WHERE access_key = ? AND user_id = ?")
        .bind(&key)
        .bind(&user.id)
        .execute(&state.storage.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "access key not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn admin_stats(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let db = &state.storage.db;
    let (users, active_users): (i64, i64) =
        sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(CASE WHEN disabled = 0 THEN 1 ELSE 0 END), 0) FROM users")
            .fetch_one(db)
            .await?;
    let (buckets,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM buckets")
        .fetch_one(db)
        .await?;
    let (objects, stored_bytes): (i64, Option<i64>) =
        sqlx::query_as("SELECT COUNT(*), SUM(size) FROM objects")
            .fetch_one(db)
            .await?;
    let accounts = state.storage.accounts().await?;
    let capacity_bytes: i64 = accounts.iter().filter_map(|a| a.quota_total).sum();
    let used_bytes: i64 = accounts.iter().map(|a| a.quota_used).sum();
    Ok(Json(json!({
        "users": users,
        "active_users": active_users,
        "buckets": buckets,
        "objects": objects,
        "stored_bytes": stored_bytes.unwrap_or(0),
        "accounts": accounts.len(),
        "capacity_bytes": capacity_bytes,
        "used_bytes": used_bytes,
    })))
}

async fn admin_list_users(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let rows: Vec<(String, String, String, String, bool, i64, i64, i64, i64, Option<i64>)> =
        sqlx::query_as(
            "SELECT
                u.id,
                u.email,
                u.name,
                u.role,
                u.disabled,
                u.created_at,
                (SELECT COUNT(*) FROM buckets b WHERE b.user_id = u.id) AS bucket_count,
                (SELECT COUNT(*) FROM accounts a WHERE a.user_id = u.id) AS account_count,
                (SELECT COUNT(*) FROM access_keys k WHERE k.user_id = u.id) AS key_count,
                (SELECT SUM(o.size) FROM objects o JOIN buckets b ON b.name = o.bucket WHERE b.user_id = u.id) AS stored_bytes
             FROM users u
             ORDER BY u.created_at ASC",
        )
        .fetch_all(&state.storage.db)
        .await?;
    Ok(Json(Value::Array(
        rows.into_iter()
            .map(
                |(
                    id,
                    email,
                    name,
                    role,
                    disabled,
                    created_at,
                    buckets,
                    accounts,
                    access_keys,
                    stored_bytes,
                )| {
                    json!({
                        "id": id,
                        "email": email,
                        "name": name,
                        "role": role,
                        "disabled": disabled,
                        "created_at": created_at,
                        "buckets": buckets,
                        "accounts": accounts,
                        "access_keys": access_keys,
                        "stored_bytes": stored_bytes.unwrap_or(0),
                    })
                },
            )
            .collect(),
    )))
}

#[derive(Deserialize)]
struct AdminUserPatch {
    disabled: Option<bool>,
    role: Option<String>,
}

async fn admin_update_user(
    State(state): State<AppState>,
    Extension(admin_user): Extension<User>,
    Path(id): Path<String>,
    Json(body): Json<AdminUserPatch>,
) -> ApiResult<Json<Value>> {
    if id == admin_user.id {
        return Err(bad_request("You cannot modify your own account status"));
    }
    if id == "admin" {
        return Err(bad_request("The root platform admin cannot be modified"));
    }
    let target = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.storage.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "user not found".into()))?;

    if let Some(disabled) = body.disabled {
        sqlx::query("UPDATE users SET disabled = ? WHERE id = ?")
            .bind(disabled)
            .bind(&id)
            .execute(&state.storage.db)
            .await?;
    }
    if let Some(role) = body.role {
        if role != "admin" && role != "user" {
            return Err(bad_request("Role must be 'admin' or 'user'"));
        }
        sqlx::query("UPDATE users SET role = ? WHERE id = ?")
            .bind(&role)
            .bind(&id)
            .execute(&state.storage.db)
            .await?;
    }
    let updated = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
        .bind(&target.id)
        .fetch_one(&state.storage.db)
        .await?;
    Ok(Json(json!(updated)))
}
