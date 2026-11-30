use board_card_service::board::{
    create_board,
    delete_board,
    list_boards,
    update_board
};

use sqlx::{
    PgPool,
    postgres::PgPoolOptions
};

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
    sqlx::query("CREATE TEMP TABLE \"user\" (id INTEGER PRIMARY KEY, role TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("create temporary users table");
    sqlx::query("INSERT INTO \"user\" (id, role) VALUES (1, 'project_manager')")
        .execute(pool)
        .await
        .expect("insert test user");
    sqlx::query(
        "CREATE TEMP TABLE board 
        (id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY, 
        title VARCHAR(100) NOT NULL, 
        description VARCHAR(4000), 
        owner_user_id INTEGER REFERENCES \"user\"(id), 
        created_at TIMESTAMPTZ NOT NULL DEFAULT now(), 
        updated_at TIMESTAMPTZ NOT NULL DEFAULT now())",
    )
    .execute(pool)
    .await
    .expect("create temporary board table");
    sqlx::query("CREATE UNIQUE INDEX board_name_unique_ci ON board (lower(title))")
        .execute(pool)
        .await
        .expect("create board name index");
}

#[tokio::test]
async fn list_empty_multiple_create_rename_and_delete() {
    let pool = test_pool().await;
    create_test_table(&pool).await;
    assert!(list_boards(&pool, 1, false).await.unwrap().is_empty());
    assert!(create_board(&pool, 1, " ", None).await.is_err());
    create_board(&pool, 1, "first", Some("")).await.unwrap();
    create_board(&pool, 1, "second", None).await.unwrap();
    let boards = list_boards(&pool, 1, false).await.unwrap();
    assert_eq!(boards.len(), 2);
    assert!(
        boards
            .iter()
            .any(|board| board.title == "first" && board.description.as_deref() == Some(""))
    );
    let id = boards
        .iter()
        .find(|board| board.title == "second")
        .unwrap()
        .id;
    assert_eq!(
        update_board(&pool, id, 1, false, "renamed", None)
            .await
            .unwrap()
            .unwrap()
            .title,
        "renamed"
    );
    assert!(
        update_board(&pool, i32::MAX, 1, false, "missing", None)
            .await
            .unwrap()
            .is_none()
    );
    assert!(delete_board(&pool, id, 1, false).await.unwrap());
    assert!(!delete_board(&pool, id, 1, false).await.unwrap());
}

#[tokio::test]
async fn duplicate_id_and_overlong_title_return_database_errors() {
    let pool = test_pool().await;
    create_test_table(&pool).await;
    create_board(&pool, 1, "one", None).await.unwrap();
    assert!(create_board(&pool, 1, "ONE", None).await.is_err());
    assert!(
        create_board(&pool, 1, &"x".repeat(101), None)
            .await
            .is_err()
    );
    assert_eq!(list_boards(&pool, 1, false).await.unwrap().len(), 1);
}
