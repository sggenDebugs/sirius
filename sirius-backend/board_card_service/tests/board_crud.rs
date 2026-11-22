use board_card_service::board::{create_board, delete_board, get_all_boards, rename_board_title};
use sqlx::{PgPool, postgres::PgPoolOptions};

async fn test_pool() -> PgPool {
    let _ = dotenvy::from_path("../.env");
    let url = std::env::var("TEST_DATABASE_URL").expect(
        "TEST_DATABASE_URL must be set to a running disposable PostgreSQL database. Start one with `export TEST_DATABASE_URL=\"$(pg_tmp)\"` before running cargo test.",
    );
    // PostgreSQL temporary tables belong to one session. Keep the pool at one
    // connection so setup and every CRUD query use the same session.
    PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("failed to connect to TEST_DATABASE_URL. Check that the database is running and the URL is valid.")
}

async fn create_test_table(pool: &PgPool) {
    sqlx::query("CREATE TEMP TABLE board (id INT4 PRIMARY KEY, title VARCHAR(255) NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now())")
        .execute(pool).await.expect("create temporary board table");
}

#[tokio::test]
async fn list_empty_multiple_create_rename_and_delete() {
    let pool = test_pool().await;
    create_test_table(&pool).await;
    assert!(get_all_boards(&pool).await.unwrap().is_empty());
    assert_eq!(create_board(&pool, i32::MIN, "").await.unwrap(), i32::MIN);
    assert_eq!(create_board(&pool, i32::MAX, "second").await.unwrap(), i32::MAX);
    let boards = get_all_boards(&pool).await.unwrap();
    assert_eq!(boards.len(), 2);
    assert!(boards.iter().any(|b| b.id == i32::MIN && b.title.is_empty()));
    assert_eq!(rename_board_title(&pool, i32::MAX, "renamed").await.unwrap(), i32::MAX);
    assert_eq!(delete_board(&pool, i32::MIN).await.unwrap(), i32::MIN);
    assert!(delete_board(&pool, i32::MIN).await.is_err());
    assert!(rename_board_title(&pool, 123, "missing").await.is_err());
    assert!(delete_board(&pool, 123).await.is_err());
}

#[tokio::test]
async fn duplicate_id_and_overlong_title_return_database_errors() {
    let pool = test_pool().await;
    create_test_table(&pool).await;
    create_board(&pool, 1, "one").await.unwrap();
    assert!(create_board(&pool, 1, "duplicate").await.is_err());
    assert!(create_board(&pool, 2, &"x".repeat(256)).await.is_err());
    assert_eq!(get_all_boards(&pool).await.unwrap().len(), 1);
}
