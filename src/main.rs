use std::{
    env,
    net::{IpAddr, SocketAddr},
    process::ExitCode,
};

use axum::Router;
use sqlx::postgres::PgConnectOptions;
use tokio::net::TcpListener;
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;
use tracing_subscriber::EnvFilter;

use todo_axum_api::{api, store::PostgresStore};

#[tokio::main]
async fn main() -> ExitCode {
    // Settings can come from a .env file. Real environment variables win.
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("todo-axum-api can't start: {problem}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let address = SocketAddr::new(
        // There are no accounts, so by default only this machine can connect.
        setting("HOST", IpAddr::from([127, 0, 0, 1]))?,
        setting("PORT", 3000)?,
    );
    let database: PgConnectOptions = env::var("DATABASE_URL")
        .map_err(|_| "DATABASE_URL isn't set. Copy .env.example to .env to get one")?
        .parse()
        .map_err(|e| format!("DATABASE_URL isn't a Postgres address: {e}"))?;

    let store = PostgresStore::connect(database)
        .await
        .map_err(|e| format!("the database didn't answer: {e}"))?;
    let listener = TcpListener::bind(address)
        .await
        .map_err(|e| format!("{address} isn't free: {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    println!("Listening on http://{address}");

    axum::serve(listener, with_logs(api(store.clone())))
        .with_graceful_shutdown(asked_to_stop())
        .await
        .map_err(|e| e.to_string())?;
    store.close().await;
    Ok(())
}

/// Reads one setting, and refuses a bad value instead of guessing.
fn setting<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match env::var(name) {
        Ok(value) => value
            .parse()
            .map_err(|_| format!("{name} can't be \"{value}\"")),
        Err(_) => Ok(default),
    }
}

/// One line for every request: method, path, status and how long it took.
fn with_logs(router: Router) -> Router {
    router.layer(
        TraceLayer::new_for_http()
            .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
            .on_response(DefaultOnResponse::new().level(Level::INFO))
            // The handlers already log what went wrong, with the reason.
            .on_failure(()),
    )
}

/// Ctrl+C, or the signal Docker sends. Requests in progress get to finish.
async fn asked_to_stop() {
    let ctrl_c = async { tokio::signal::ctrl_c().await.expect("Ctrl+C can be heard") };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM can be heard")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}
