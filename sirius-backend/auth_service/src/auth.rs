use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use argon2::{
    password_hash, Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier,
    Version,
};
use axum::{
    extract::State,
    http::{header::SET_COOKIE, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use jsonwebtoken::{encode, EncodingKey, Header};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::net::TcpListener;
use validator::Validate;

const SESSION_TTL_SECS: u64 = 3600;
const MAX_PASSWORD_BYTES: usize = 128;
const SALT_LEN: usize = 16;

// OWASP minimum for Argon2id: 19 MiB memory, 2 iterations, 1 lane.
pub const M_COST_KIB: u32 = 19 * 1024;
pub const T_COST: u32 = 2;
pub const P_COST: u32 = 1;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_key: Arc<EncodingKey>,
    pub argon2: Arc<Argon2<'static>>,
    /// Parsed once at startup. Verified against when the email is unknown, so
    /// unknown and wrong-password logins spend the same Argon2 work.
    pub dummy_hash: PasswordHash,
}

#[derive(Deserialize, Validate)]
pub struct LoginRequest {
    #[validate(email, length(max = 254))]
    pub email: String,
    pub password: SecretString,
}

/// Database row. Not `Serialize`: the hash must never leave the process.
#[derive(sqlx::FromRow)]
struct UserRow {
    id: i64,
    password: String,
}

#[derive(Serialize)]
struct Claims {
    sub: String, // RFC 7519: `sub` is a string
    exp: u64,
}

#[derive(Serialize)]
pub struct AuthResponse {
    pub message: &'static str,
    pub user_id: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("invalid input")]
    InvalidInput,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("stored password hash is malformed")]
    CorruptHash(password_hash::phc::Error),
    #[error("argon2 failure: {0}")]
    Argon2(password_hash::Error),
    #[error("os rng failure: {0:?}")]
    Random(getrandom::Error),
    #[error("internal failure: {0}")]
    Internal(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("token error: {0}")]
    Token(#[from] jsonwebtoken::errors::Error),
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::InvalidInput => StatusCode::BAD_REQUEST,
            // Same status for unknown email and wrong password: no account enumeration.
            Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::CorruptHash(_)
            | Self::Argon2(_)
            | Self::Random(_)
            | Self::Internal(_)
            | Self::Database(_)
            | Self::Token(_) => {
                tracing::error!(error = %self, "login internal failure");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        status.into_response()
    }
}

/// Fill a fresh salt from the OS CSPRNG. Never reuse or derive salts.
fn os_salt() -> Result<[u8; SALT_LEN], AuthError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(AuthError::Random)?;
    Ok(salt)
}

/// Returns `Ok(true)` on match, `Ok(false)` on wrong password, and `Err` for
/// anything else, so an Argon2 failure is never mistaken for a bad password.
fn verify(
    argon2: &Argon2<'static>,
    password: &[u8],
    stored: &PasswordHash,
) -> Result<bool, password_hash::Error> {
    match argon2.verify_password(password, stored) {
        Ok(()) => Ok(true),
        Err(password_hash::Error::PasswordInvalid) => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn make_dummy_hash(argon2: &Argon2<'static>) -> Result<PasswordHash, AuthError> {
    let salt = os_salt()?;
    argon2
        .hash_password_with_salt(b"dummy-password-never-matches", &salt)
        .map_err(AuthError::Argon2)
}

pub fn hash_password(argon2: &Argon2<'static>, password: &str) -> Result<String, AuthError> {
    let salt = os_salt()?;
    argon2
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(AuthError::Argon2)
}

#[tracing::instrument(skip(state, payload), fields(http.status_code))]
pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<impl IntoResponse, AuthError> {
    if payload.validate().is_err() {
        tracing::Span::current().record("http.status_code", 400);
        return Err(AuthError::InvalidInput);
    }
    if payload.password.expose_secret().len() > MAX_PASSWORD_BYTES {
        tracing::Span::current().record("http.status_code", 400);
        return Err(AuthError::InvalidInput);
    }

    let user = sqlx::query_as!(
        UserRow,
        "SELECT id, password FROM users WHERE email = $1",
        payload.email
    )
    .fetch_optional(&state.pool)
    .await?;

    let stored = match &user {
        Some(u) => PasswordHash::new(&u.password)
            .map_err(|e| AuthError::CorruptHash(e))?,
        None => state.dummy_hash.clone(),
    };

    // Argon2 is CPU- and memory-heavy: keep it off the async runtime threads.
    let argon2 = Arc::clone(&state.argon2);
    let password = payload.password;
    let verified = tokio::task::spawn_blocking(move || {
        verify(&argon2, password.expose_secret().as_bytes(), &stored)
    })
    .await
    .map_err(|e| AuthError::Internal(format!("verification task failed: {e}")))?
    .map_err(AuthError::Argon2)?;

    let user = match (user, verified) {
        (Some(u), true) => u,
        _ => {
            tracing::Span::current().record("http.status_code", 401);
            return Err(AuthError::InvalidCredentials);
        }
    };

    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| AuthError::Internal(format!("system clock before epoch: {e}")))?
        .as_secs()
        + SESSION_TTL_SECS;

    let claims = Claims {
        sub: user.id.to_string(),
        exp,
    };
    let token = encode(&Header::default(), &claims, &state.jwt_key)?;
    tracing::Span::current().record("http.status_code", 200);
    tracing::info!("login request completed");

    let cookie = format!(
        "auth_token={token}; HttpOnly; Secure; Path=/; Max-Age={SESSION_TTL_SECS}; SameSite=Strict"
    );

    Ok((
        StatusCode::OK,
        [(SET_COOKIE, cookie)],
        Json(AuthResponse {
            message: "Login successful",
            user_id: user.id,
        }),
    ))
}
