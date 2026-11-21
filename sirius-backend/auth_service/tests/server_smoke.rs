mod common;

use std::{io::{Read, Write}, net::TcpStream, process::Command, thread, time::Duration};

use common::{command_in_empty_dir, failure_output, reserve_port, stderr, ServerGuard, TEST_JWT_SECRET};

const UNREACHABLE_DATABASE: &str = "postgres://postgres:postgres@127.0.0.1:1/postgres";

#[test]
fn missing_jwt_secret_exits_with_clear_error() {
    let (mut command, _directory) = command_in_empty_dir();
    command.env("DATABASE_URL", UNREACHABLE_DATABASE);
    let output = failure_output(command);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("JWT_SECRET must be set"));
    assert!(!stderr(&output).contains(TEST_JWT_SECRET));
}

#[test]
fn missing_database_url_exits_with_clear_error() {
    let (mut command, _directory) = command_in_empty_dir();
    command.env("JWT_SECRET", TEST_JWT_SECRET);
    let output = failure_output(command);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("DATABASE_URL must be set"));
}

#[test]
fn invalid_database_url_exits_without_panic() {
    let (mut command, _directory) = command_in_empty_dir();
    command.env("JWT_SECRET", TEST_JWT_SECRET).env("DATABASE_URL", "not-a-url");
    let output = failure_output(command);
    let error = stderr(&output);
    assert!(!output.status.success());
    assert!(error.contains("failed to connect to the database configured by DATABASE_URL"));
    assert!(!error.contains("panicked at"));
    assert!(!error.contains("RUST_BACKTRACE"));
}

#[test]
fn unreachable_database_exits_with_connection_context() {
    let (mut command, _directory) = command_in_empty_dir();
    command.env("JWT_SECRET", TEST_JWT_SECRET).env("DATABASE_URL", UNREACHABLE_DATABASE);
    let output = failure_output(command);
    let error = stderr(&output);
    assert!(!output.status.success());
    assert!(error.contains("failed to connect to the database configured by DATABASE_URL"));
    assert!(!error.contains("postgres:postgres"));
}

#[test]
fn malformed_dotenv_fails_with_load_error() {
    let (mut command, directory) = command_in_empty_dir();
    std::fs::write(directory.path().join(".env"), "'unterminated\n").unwrap();
    command.env("JWT_SECRET", TEST_JWT_SECRET).env("DATABASE_URL", UNREACHABLE_DATABASE);
    let output = failure_output(command);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("failed to load .env"));
}

#[test]
fn environment_values_work_without_dotenv_file() {
    let (mut command, _directory) = command_in_empty_dir();
    command
        .env("JWT_SECRET", TEST_JWT_SECRET)
        .env("DATABASE_URL", UNREACHABLE_DATABASE);
    let output = failure_output(command);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("failed to connect to the database configured by DATABASE_URL"));
    assert!(!stderr(&output).contains("DATABASE_URL must be set"));
}

#[test]
fn environment_overrides_dotenv_values() {
    let (mut command, directory) = command_in_empty_dir();
    std::fs::write(
        directory.path().join(".env"),
        "JWT_SECRET=from-dotenv-secret\nDATABASE_URL=postgres://dotenv:secret@127.0.0.1:1/postgres\n",
    ).unwrap();
    command
        .env("JWT_SECRET", TEST_JWT_SECRET)
        .env("DATABASE_URL", UNREACHABLE_DATABASE);
    let output = failure_output(command);
    let error = stderr(&output);
    assert!(!output.status.success());
    assert!(error.contains("failed to connect to the database configured by DATABASE_URL"));
    assert!(!error.contains("dotenv:secret"));
}

#[test]
fn server_routes_login_and_rejects_other_routes_methods_and_large_bodies() {
    let database_url = match std::env::var("TEST_DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            eprintln!("skipping live HTTP smoke case: set TEST_DATABASE_URL to a disposable PostgreSQL database");
            return;
        }
    };
    let port = reserve_port();
    let mut server = ServerGuard::spawn(&database_url, port);
    assert!(server.wait_ready(), "server did not become ready");

    let mut stream = TcpStream::connect(&server.address).unwrap();
    stream.write_all(b"GET /does-not-exist HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 404"));

    let mut stream = TcpStream::connect(&server.address).unwrap();
    stream.write_all(b"GET /api/login HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 405"));

    let body = "x".repeat(16 * 1024 + 1);
    let request = format!(
        "POST /api/login HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(), body
    );
    let mut stream = TcpStream::connect(&server.address).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 413"));
}

#[test]
fn bind_address_is_validated_before_network_start() {
    let (mut command, _directory) = command_in_empty_dir();
    command
        .env("JWT_SECRET", TEST_JWT_SECRET)
        .env("DATABASE_URL", UNREACHABLE_DATABASE)
        .env("BIND_ADDR", "not-an-address");
    let output = failure_output(command);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("BIND_ADDR must be a valid socket address"));
}

#[test]
fn configured_bind_address_is_used_when_database_is_available() {
    let database_url = match std::env::var("TEST_DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            eprintln!("skipping bind smoke case: set TEST_DATABASE_URL to a disposable PostgreSQL database");
            return;
        }
    };
    let port = reserve_port();
    let address = format!("127.0.0.1:{port}");
    let mut command = Command::new(env!("CARGO_BIN_EXE_auth_service"));
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("DATABASE_URL", database_url)
        .env("JWT_SECRET", TEST_JWT_SECRET)
        .env("BIND_ADDR", &address)
        .env("RUST_LOG", "warn");
    let mut child = command.spawn().expect("start server");
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut connected = false;
    while std::time::Instant::now() < deadline {
        if child.try_wait().ok().flatten().is_some() { break; }
        if TcpStream::connect(&address).is_ok() { connected = true; break; }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(connected, "server did not bind to configured address");
}
