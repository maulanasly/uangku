use tokio::{net::TcpListener, signal};
use tracing_subscriber::EnvFilter;
use uangku_api::{AppState, config::Config, db};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("uangku_api=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env();
    let pool = db::connect(&config.database_url, 5).await?;
    let app = uangku_api::app(AppState { pool }, &config.cors_origin);

    let listener = TcpListener::bind(&config.bind).await?;
    tracing::info!(bind = %config.bind, "uangku-api listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = signal::ctrl_c().await;
    tracing::info!("shutting down");
}
