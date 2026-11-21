use std::{env, net::SocketAddr, process::ExitCode, sync::Arc};

use argon2::{Algorithm, Argon2, Params, Version};
use auth_service::auth::{login, make_dummy_hash, AppState, M_COST_KIB, P_COST, T_COST};
use axum::{extract::DefaultBodyLimit, routing::post, Router};
use jsonwebtoken::EncodingKey;
use sqlx::PgPool;
use tokio::net::TcpListener;

const DEFAULT_BIND_ADDR: &str = "127.0.0.1:8080";
const MAX_REQUEST_BODY_BYTES: usize = 16 * 1024;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt::init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    jsonwebtoken::crypto::rust_crypto::DEFAULT_PROVIDER
        .install_default()
        .map_err(|_| "failed to install JWT crypto provider".to_owned())?;

    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(dotenvy::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("failed to load .env: {error}")),
    }

    let database_url = env::var("DATABASE_URL")
        .map_err(|_| "DATABASE_URL must be set".to_owned())?;
    let jwt_secret = env::var("JWT_SECRET").map_err(|_| "JWT_SECRET must be set".to_owned())?;
    let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_owned());
    let bind_addr: SocketAddr = bind_addr
        .parse()
        .map_err(|_| format!("BIND_ADDR must be a valid socket address (got {bind_addr})"))?;

    let pool = PgPool::connect(&database_url)
        .await
        .map_err(|_| "failed to connect to the database configured by DATABASE_URL".to_owned())?;

    let params = Params::new(M_COST_KIB, T_COST, P_COST, None)
        .map_err(|error| format!("failed to configure Argon2 parameters: {error}"))?;
    let argon2 = Arc::new(Argon2::new(Algorithm::Argon2id, Version::V0x13, params));
    let dummy_hash = make_dummy_hash(&argon2)
        .map_err(|error| format!("failed to generate Argon2 dummy hash: {error}"))?;

    let state = AppState {
        pool,
        jwt_key: Arc::new(EncodingKey::from_secret(jwt_secret.as_bytes())),
        argon2,
        dummy_hash,
    };
    let app = Router::new()
        .route("/api/login", post(login))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
        .with_state(state);

    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|error| format!("failed to bind {bind_addr}: {error}"))?;
    let listening_addr = listener
        .local_addr()
        .map_err(|error| format!("failed to read listening address: {error}"))?;
    tracing::info!(%listening_addr, "server listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|error| format!("server error: {error}"))
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};

        let mut terminate = signal(SignalKind::terminate()).expect("register SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
