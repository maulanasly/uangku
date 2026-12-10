use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    pub cors_origin: String,
    /// Read the client address from `X-Forwarded-For`. Only safe behind a proxy
    /// that overwrites the header; otherwise clients can spoof it.
    pub trust_proxy: bool,
    pub secure_cookies: bool,
    pub open_registration: bool,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            database_url: env::var("UANGKU_DATABASE_URL")
                .unwrap_or_else(|_| "sqlite://./data/uangku.sqlite".to_string()),
            bind: env::var("UANGKU_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_string()),
            cors_origin: env::var("UANGKU_CORS_ORIGIN")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
            trust_proxy: env::var("UANGKU_TRUST_PROXY").as_deref() == Ok("1"),
            // Anything but "open" closes it, so a typo fails safe.
            open_registration: env::var("UANGKU_REGISTRATION").map_or(true, |v| v == "open"),
            secure_cookies: env::var("UANGKU_SECURE_COOKIES").as_deref() != Ok("0"),
        }
    }
}
