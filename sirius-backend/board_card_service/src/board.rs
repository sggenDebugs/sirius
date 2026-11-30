use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};

#[derive(Debug, Serialize, FromRow)]
pub struct Board {
    pub id: i32,
    pub title: String,
    pub description: Option<String>,
    pub owner_user_id: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct NewBoard {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BoardUpdate {
    pub name: String,
    pub description: Option<String>,
}

pub async fn list_boards(
    pool: &PgPool,
    user_id: i32,
    is_admin: bool,
) -> Result<Vec<Board>, sqlx::Error> {
    sqlx::query_as::<_, Board>(
        "SELECT id, title, description, owner_user_id, created_at, updated_at \
         FROM board WHERE owner_user_id = $1 OR $2 ORDER BY updated_at DESC, id DESC",
    )
    .bind(user_id)
    .bind(is_admin)
    .fetch_all(pool)
    .await
}

pub async fn create_board(
    pool: &PgPool,
    user_id: i32,
    title: &str,
    description: Option<&str>,
) -> Result<Board, sqlx::Error> {
    if title.trim().is_empty() {
        return Err(sqlx::Error::Protocol(
            "board title must not be empty".into(),
        ));
    }
    sqlx::query_as::<_, Board>(
        "INSERT INTO board (title, description, owner_user_id) VALUES ($1, $2, $3) \
         RETURNING id, title, description, owner_user_id, created_at, updated_at",
    )
    .bind(title)
    .bind(description)
    .bind(user_id)
    .fetch_one(pool)
    .await
}

pub async fn update_board(
    pool: &PgPool,
    id: i32,
    user_id: i32,
    is_admin: bool,
    title: &str,
    description: Option<&str>,
) -> Result<Option<Board>, sqlx::Error> {
    sqlx::query_as::<_, Board>(
        "UPDATE board SET title = $3, description = $4, updated_at = now() \
         WHERE id = $1 AND (owner_user_id = $2 OR $5) \
         RETURNING id, title, description, owner_user_id, created_at, updated_at",
    )
    .bind(id)
    .bind(user_id)
    .bind(title)
    .bind(description)
    .bind(is_admin)
    .fetch_optional(pool)
    .await
}

pub async fn delete_board(
    pool: &PgPool,
    id: i32,
    user_id: i32,
    is_admin: bool,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM board WHERE id = $1 AND (owner_user_id = $2 OR $3)")
        .bind(id)
        .bind(user_id)
        .bind(is_admin)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}
