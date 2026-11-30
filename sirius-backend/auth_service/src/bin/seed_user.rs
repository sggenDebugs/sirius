use std::env;

use argon2::{Algorithm, Argon2, Params, Version};
use auth_service::auth::{hash_password, M_COST_KIB, P_COST, T_COST};
use sqlx::PgPool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let id = env::var("SEED_ID").unwrap_or_else(|_| "1".to_owned()).parse::<i32>()?;
    let email = env::var("SEED_EMAIL")?;
    let password = env::var("SEED_PASSWORD")?;
    let role = env::var("SEED_ROLE").unwrap_or_else(|_| "viewer".to_owned());
    let database_url = env::var("DATABASE_URL")?;
    if password.len() > 128 {
        return Err("SEED_PASSWORD must be at most 128 bytes".into());
    }

    let params = Params::new(M_COST_KIB, T_COST, P_COST, None)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let password_hash = hash_password(&argon2, &password)?;
    let pool = PgPool::connect(&database_url).await?;
    let result = sqlx::query(
        "INSERT INTO public.\"user\" (id, email, password, role) \
         SELECT $1, $2, $3, $4 \
         WHERE NOT EXISTS (SELECT 1 FROM public.\"user\" WHERE id = $1 AND email = $2)",
    )
    .bind(id)
    .bind(&email)
    .bind(password_hash)
    .bind(role)
    .execute(&pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err("email already exists; no user was changed".into());
    }
    println!("Seed user created for {email}");
    Ok(())
}
