use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};

#[derive(Debug, FromRow)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub password: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl User {
    async fn register_user(pool: &PgPool, email: &str, password: &str) -> Result<u32, &'static str> {
        // Simulated database: a HashMap of users
        let mut users = sqlx::query!("SELECT COUNT(*) FROM users")
            .fetch_all(pool)
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.id as u32, User {
                id: row.id,
                email: row.email,
                password: row.password,
                role: row.role,
                created_at: row.created_at,
                updated_at: row.updated_at,
            }))
            .collect::<std::collections::HashMap<u32, User>>();
        // get the last user id from the database and increment it for the new user
        let mut last_user_id: sqlx::query_as!(
            User,
            "SELECT id FROM users ORDER BY id DESC LIMIT 1")
            .fetch_one(pool)
            .await
            .map(|user| user.id)
            .unwrap_or(0);
        // Check if the username already exists
        if users.values().any(|user| user.username == username) {
            return Err("Username already exists");
        }
        // Create a new user and add to the database
    let inserted_id: (i32,) = sqlx::query_as(
        "INSERT INTO users (id, email, password) VALUES ($1, $2, $3) RETURNING id"
    )
    .bind(last_user_id + 1)
    .bind(email)
    .bind(password)
    .fetch_one(pool)
    .await?;
        Ok(new_user.id)
    }
}
