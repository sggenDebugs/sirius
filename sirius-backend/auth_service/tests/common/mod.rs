use std::{net::TcpListener, process::{Child, Command, Output}, thread, time::{Duration, Instant}};

pub const TEST_JWT_SECRET: &str = "server-smoke-test-secret-at-least-32-bytes";

pub struct ServerGuard {
    child: Child,
    _directory: tempfile::TempDir,
    pub address: String,
}

impl ServerGuard {
    pub fn spawn(database_url: &str, port: u16) -> Self {
        let address = format!("127.0.0.1:{port}");
        let directory = tempfile::tempdir().expect("create server directory");
        let child = Command::new(env!("CARGO_BIN_EXE_auth_service"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("DATABASE_URL", database_url)
            .env("JWT_SECRET", TEST_JWT_SECRET)
            .env("BIND_ADDR", &address)
            .env("RUST_LOG", "warn")
            .current_dir(directory.path())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn server binary");
        Self { child, _directory: directory, address }
    }

    pub fn wait_ready(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if self.child.try_wait().ok().flatten().is_some() {
                return false;
            }
            if std::net::TcpStream::connect(&self.address).is_ok() {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn command_in_empty_dir() -> (Command, tempfile::TempDir) {
    let directory = tempfile::tempdir().expect("create test working directory");
    let mut command = Command::new(env!("CARGO_BIN_EXE_auth_service"));
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .current_dir(directory.path());
    (command, directory)
}

pub fn reserve_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("reserve loopback port");
    listener.local_addr().unwrap().port()
}

pub fn failure_output(mut command: Command) -> Output {
    command.output().expect("run server process")
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
