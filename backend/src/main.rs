mod chunking;
mod db;
mod export;
mod jobs;
mod llm;
mod models;
mod routes;

use std::{net::SocketAddr, str::FromStr, sync::Arc};
use tokio::sync::Semaphore;

use anyhow::Context;
use axum::extract::DefaultBodyLimit;
use llm::RoutedLlmProvider;
use routes::AppState;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    SqlitePool,
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "novelplot_backend=debug,tower_http=info,axum=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://novelplot.db".to_string());
    let options = SqliteConnectOptions::from_str(&database_url)
        .with_context(|| format!("invalid DATABASE_URL: {database_url}"))?
        .create_if_missing(true);
    let pool: SqlitePool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
        .context("connect sqlite database")?;

    db::init_db(&pool).await.context("initialize database")?;

    let state = AppState {
        llm: Arc::new(RoutedLlmProvider::new(pool.clone())),
        pool,
        batch_semaphore: Arc::new(Semaphore::new(4)),
    };

    let app = routes::router(state)
        .layer(DefaultBodyLimit::max(200 * 1024 * 1024))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let bind_addr = std::env::var("NOVELPLOT_BIND").unwrap_or_else(|_| "127.0.0.1:27789".into());
    let addr: SocketAddr = bind_addr
        .parse()
        .with_context(|| format!("invalid NOVELPLOT_BIND: {bind_addr}"))?;
    tracing::info!("NovelPlot backend listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
