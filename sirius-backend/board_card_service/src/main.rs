use std::{env, process::ExitCode};

use sqlx::postgres::PgPoolOptions;
use board_card_service::board::{get_all_boards, create_board, rename_board_title, delete_board};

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
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(dotenvy::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("failed to load .env: {error}")),
    }

    let database_url = env::var("DATABASE_URL")
        .map_err(|_| "DATABASE_URL must be set".to_owned())?;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .map_err(|_| "failed to connect to the database configured by DATABASE_URL".to_owned())?;

    match get_all_boards(&pool).await {
        Ok(boards) => {
            for board in &boards {
                println!("ID: {}, Title: {}, Created At: {}", board.id, board.title, board.created_at);
            }
        }
        Err(e) => eprintln!("Error fetching boards: {}", e),
    }

    // match create_board(&pool, 8, "New Board").await {
    //     Ok(created_id) => println!("Created board with ID: {}", created_id),
    //     Err(e) => eprintln!("Error creating board: {}", e),
    // }

    // match rename_board_title(&pool, 1, "Updated Test Board with Time NOW").await {
    //     Ok(updated_id) => println!("Updated board with ID: {}", updated_id),
    //     Err(e) => eprintln!("Error updating board: {}", e),
    // }

    // match delete_board(&pool, 8).await {
    //     Ok(deleted_id) => println!("Deleted board with ID: {}", deleted_id),
    //     Err(e) => eprintln!("Error deleting board: {}", e),
    // }

    Ok(())
}
