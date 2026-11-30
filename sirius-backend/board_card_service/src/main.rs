use std::{env, process::ExitCode};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

use board_card_service::board::{
    Board, BoardUpdate, NewBoard, create_board, delete_board, list_boards, update_board,
};

use jsonwebtoken::{DecodingKey, Validation, decode};

use serde::{Deserialize, Serialize};

use sqlx::{PgPool, postgres::PgPoolOptions};

use tokio::net::TcpListener;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    jwt_key: DecodingKey,
}

#[derive(Deserialize, Serialize)]
struct Claims {
    sub: String,
    exp: u64,
}

struct User {
    id: i32,
    role: String,
}

#[derive(Debug)]
enum ApiError {
    Unauthorized,
    Forbidden,
    BadRequest(&'static str),
    NotFound,
    Conflict,
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "authentication required"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "insufficient permissions"),
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            Self::NotFound => (StatusCode::NOT_FOUND, "board not found"),
            Self::Conflict => (
                StatusCode::CONFLICT,
                "a board with this name already exists",
            ),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal server error"),
        };
        (status, message).into_response()
    }
}

#[tokio::main]
async fn main() -> ExitCode {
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
    let database_url =
        env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_owned())?;
    let jwt_secret = env::var("JWT_SECRET").map_err(|_| "JWT_SECRET must be set".to_owned())?;
    let bind_addr = env::var("BOARD_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8081".to_owned());
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await
        .map_err(|_| "failed to connect to DATABASE_URL".to_owned())?;
    let state = AppState {
        pool,
        jwt_key: DecodingKey::from_secret(jwt_secret.as_bytes()),
    };
    let app = Router::new()
        .route("/api/boards", get(get_boards).post(post_board))
        .route(
            "/api/boards/:id",
            axum::routing::put(put_board).delete(delete_board_handler),
        )
        .with_state(state);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .map_err(|error| format!("failed to bind {bind_addr}: {error}"))?;
    axum::serve(listener, app)
        .await
        .map_err(|error| format!("server error: {error}"))
}

async fn authenticate(
    headers: &HeaderMap,
    state: &AppState
) -> Result<User, ApiError> {
    let token = bearer_token(headers)
        .or_else(|| cookie_token(headers))
        .ok_or(ApiError::Unauthorized)?;
    let claims = decode::<Claims>(token, &state.jwt_key, &Validation::default())
        .map_err(|_| ApiError::Unauthorized)?
        .claims;
    let id = claims
        .sub
        .parse::<i32>()
        .map_err(|_| ApiError::Unauthorized)?;
    sqlx::query_as::<_, (i32, String)>("SELECT id, role FROM \"user\" WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| ApiError::Internal)?
        .map(|(id, role)| User { id, role })
        .ok_or(ApiError::Unauthorized)
}

fn bearer_token(
    headers: &HeaderMap
) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn cookie_token(
    headers: &HeaderMap
) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name == "auth_token").then_some(value)
        })
}

fn is_admin(
    user: &User
) -> bool {
    user.role.eq_ignore_ascii_case("admin")
}

fn can_create(
    user: &User
) -> bool {
    is_admin(user) || user.role.eq_ignore_ascii_case("project_manager")
}

fn validate_board(
    name: &str,
    description: Option<&str>
) -> Result<(), ApiError> {
    if name.trim().is_empty() {
        return Err(ApiError::BadRequest("no input provided for name"));
    }

    if name.chars().count() > 200 {
        return Err(ApiError::BadRequest(
            "input exceeds more than 200 characters",
        ));
    }

    if description.is_some_and(|value| value.chars().count() > 200) {
        return Err(ApiError::BadRequest(
            "input exceeds more than 200 characters",
        ));
    }
    Ok(())
}

fn map_db_error(
    error: sqlx::Error
) -> ApiError {
    if let sqlx::Error::Database(db_error) = &error {
        if db_error.code().as_deref() == Some("23505") {
            return ApiError::Conflict;
        }
    }
    tracing::error!(error = %error, "board database operation failed");
    ApiError::Internal
}

async fn get_boards(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Board>>, ApiError> {
    let user = authenticate(&headers, &state).await?;
    list_boards(&state.pool, user.id, is_admin(&user))
        .await
        .map(Json)
        .map_err(map_db_error)
}

async fn post_board(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<NewBoard>,
) -> Result<(StatusCode, Json<Board>), ApiError> {
    let user = authenticate(&headers, &state).await?;
    if !can_create(&user) {
        return Err(ApiError::Forbidden);
    }

    validate_board(&payload.name, payload.description.as_deref())?;
    let board = create_board(
        &state.pool,
        user.id,
        payload.name.trim(),
        payload.description.as_deref(),
    )
    .await
    .map_err(map_db_error)?;
    Ok((StatusCode::CREATED, Json(board)))
}

async fn put_board(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i32>,
    Json(payload): Json<BoardUpdate>,
) -> Result<Json<Board>, ApiError> {
    let user = authenticate(&headers, &state).await?;
    validate_board(&payload.name, payload.description.as_deref())?;
    update_board(
        &state.pool,
        id,
        user.id,
        is_admin(&user),
        payload.name.trim(),
        payload.description.as_deref(),
    )
    .await
    .map_err(map_db_error)?
    .map(Json)
    .ok_or(ApiError::NotFound)
}

async fn delete_board_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i32>,
) -> Result<StatusCode, ApiError> {
    let user = authenticate(&headers, &state).await?;
    delete_board(&state.pool, id, user.id, is_admin(&user))
        .await
        .map_err(map_db_error)?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or(ApiError::NotFound)
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
