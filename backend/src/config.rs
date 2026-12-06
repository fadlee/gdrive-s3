use std::{env, path::PathBuf};

#[derive(Clone, Debug)]
pub struct Config {
    pub listen: String,
    pub database_url: String,
    pub admin_email: String,
    pub admin_password: String,
    pub app_secret: String,
    pub public_url: String,
    pub region: String,
    pub s3_domain: Option<String>,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    pub local_store_dir: Option<PathBuf>,
    pub s3_public_url: String,
    pub root_access_key: Option<String>,
    pub root_secret_key: Option<String>,
    pub allow_registration: bool,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.trim().is_empty())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let admin_password =
            var("ADMIN_PASSWORD").ok_or_else(|| anyhow::anyhow!("ADMIN_PASSWORD must be set"))?;
        let app_secret = var("APP_SECRET").unwrap_or_else(|| {
            tracing::warn!("APP_SECRET not set, sessions will not survive a restart");
            format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            )
        });
        let listen = var("LISTEN").unwrap_or_else(|| "0.0.0.0:9000".into());
        let port = listen.rsplit(':').next().unwrap_or("9000").to_string();
        let public_url = var("PUBLIC_URL")
            .unwrap_or_else(|| format!("http://localhost:{port}"))
            .trim_end_matches('/')
            .to_string();
        Ok(Self {
            s3_public_url: var("S3_PUBLIC_URL")
                .map(|v| v.trim_end_matches('/').to_string())
                .unwrap_or_else(|| public_url.clone()),
            public_url,
            listen,
            database_url: var("DATABASE_URL")
                .unwrap_or_else(|| "sqlite://data/gdrive-s3.db".into()),
            admin_email: var("ADMIN_EMAIL")
                .unwrap_or_else(|| "admin@gdrive-s3.local".into())
                .trim()
                .to_ascii_lowercase(),
            admin_password,
            app_secret,
            region: var("S3_REGION").unwrap_or_else(|| "us-east-1".into()),
            s3_domain: var("S3_DOMAIN"),
            google_client_id: var("GOOGLE_CLIENT_ID"),
            google_client_secret: var("GOOGLE_CLIENT_SECRET"),
            local_store_dir: var("LOCAL_STORE_DIR").map(PathBuf::from),
            root_access_key: var("S3_ACCESS_KEY"),
            root_secret_key: var("S3_SECRET_KEY"),
            allow_registration: var("ALLOW_REGISTRATION")
                .is_none_or(|v| !matches!(v.to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off")),
        })
    }

    pub fn secure_cookies(&self) -> bool {
        self.public_url.starts_with("https://")
    }

    /// Where the web console is served: the public URL plus the console prefix.
    pub fn console_url(&self) -> String {
        format!("{}{}", self.public_url, crate::console::PREFIX)
    }

    pub fn oauth_redirect_uri(&self) -> String {
        format!("{}/api/oauth/callback", self.console_url())
    }
}
