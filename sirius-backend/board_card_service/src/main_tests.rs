
use super::*;
use jsonwebtoken::{EncodingKey, Header, encode};

const TEST_SECRET: &[u8] = b"board-service-test-secret-at-least-32-bytes";

async fn test_state() -> AppState {
    let _ = dotenvy::from_path("../.env");

    let url = std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL must point to a disposable PostgreSQL database");

    jsonwebtoken::crypto::rust_crypto::DEFAULT_PROVIDER
        .install_default()
        .expect("install JWT crypto provider");

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("connect to TEST_DATABASE_URL");

    sqlx::query("CREATE TEMP TABLE \"user\" (id INTEGER PRIMARY KEY, role TEXT NOT NULL)")
        .execute(&pool)
        .await
        .expect("create temporary user table");

    sqlx::query("INSERT INTO \"user\" (id, role) VALUES (1, 'project_manager'), (2, 'admin'), (3, 'project_member')")
            .execute(&pool).await.expect("insert test users");

    sqlx::query("CREATE TEMP TABLE board (id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY, title VARCHAR(100) NOT NULL, description VARCHAR(4000), owner_user_id INTEGER REFERENCES \"user\"(id), created_at TIMESTAMPTZ NOT NULL DEFAULT now(), updated_at TIMESTAMPTZ NOT NULL DEFAULT now())")
            .execute(&pool).await.expect("create temporary board table");

    sqlx::query("CREATE UNIQUE INDEX board_name_unique_ci ON board (lower(title))")
        .execute(&pool)
        .await
        .expect("create test board index");

    AppState {
        pool,
        jwt_key: DecodingKey::from_secret(TEST_SECRET),
    }
}

fn auth_headers(user_id: i32) -> HeaderMap {
    let claims = Claims {
        sub: user_id.to_string(),
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(TEST_SECRET),
    )
    .expect("sign test token");

    let mut headers = HeaderMap::new();

    headers.insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );

    headers
}

#[tokio::test]
async fn board_creation_requires_auth_and_project_manager_or_admin_role() {
    let state = test_state().await;

    let payload = || {
        Json(NewBoard {
            name: "Roadmap".into(),
            description: None,
        })
    };

    let missing_auth = post_board(
        State(state.clone()), 
        HeaderMap::new(), 
        payload()).await;

    assert!(matches!(missing_auth, Err(ApiError::Unauthorized)));

    let viewer = post_board(
        State(state.clone()),
        auth_headers(3),
        payload()).await;

    assert!(matches!(viewer, Err(ApiError::Forbidden)));

    let manager = post_board(
        State(state.clone()),
        auth_headers(1),
        payload()).await;

    assert!(matches!(manager, Ok((StatusCode::CREATED, _))));

    let admin = post_board(
        State(state),
        auth_headers(2),
        Json(NewBoard {
            name: "Admin board".into(),
            description: None,
        }),
    )
    .await;

    assert!(matches!(admin, Ok((StatusCode::CREATED, _))));
}

#[tokio::test]
async fn board_listing_and_edits_follow_owner_and_admin_access() {
    let state = test_state().await;
    let (_, Json(board)) = post_board(
        State(state.clone()),
        auth_headers(1),
        Json(NewBoard {
            name: "Private board".into(),
            description: None,
        }),
    )
    .await
    .expect("manager can create board");

    let Json(viewer_boards) = get_boards(
        State(state.clone()),
        auth_headers(3))
        .await
        .expect("viewer can list accessible boards");

    assert!(viewer_boards.is_empty());

    let Json(admin_boards) = get_boards(
        State(state.clone()),
        auth_headers(2))
        .await
        .expect("admin can list all boards");

    assert_eq!(admin_boards.len(), 1);

    let update = || {
        Json(BoardUpdate {
            name: "Renamed".into(),
            description: None,
        })
    };

    let forbidden = put_board(
        State(state.clone()),
        auth_headers(3),
        Path(board.id),
        update(),
    )
    .await;

    assert!(matches!(forbidden, Err(ApiError::NotFound)));

    let owner = put_board(
        State(state.clone()),
        auth_headers(1),
        Path(board.id),
        update(),
    )
    .await;

    assert!(owner.is_ok());

    let admin = put_board(
        State(state),
        auth_headers(2),
        Path(board.id),
        update())
        .await;

    assert!(admin.is_ok());
}
