use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    pub cors_origin: String,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            database_url: env::var("UANGKU_DATABASE_URL")
                .unwrap_or_else(|_| "sqlite://./data/uangku.sqlite".to_string()),
            bind: env::var("UANGKU_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_string()),
            cors_origin: env::var("UANGKU_CORS_ORIGIN")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
        }
    }
}
