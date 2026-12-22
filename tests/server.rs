//! Runs the real program, the way someone who cloned the repo would.
#![cfg(feature = "server")]

use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};

use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgConnectOptions};

struct Server {
    process: Child,
    url: String,
}

impl Server {
    /// Starts on any free port and waits until it says which one it got.
    fn start(database: &str) -> Self {
        let mut process = program()
            .env("DATABASE_URL", database)
            .env("PORT", "0")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let url = BufReader::new(process.stdout.take().unwrap())
            .lines()
            .map(Result::unwrap)
            .find_map(|line| line.strip_prefix("Listening on ").map(str::to_owned))
            .expect("the server should say where it's listening");
        Self { process, url }
    }
}

impl Drop for Server {
    /// No goodbye: the hardest kind of stop there is.
    fn drop(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
    }
}

fn program() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_todo-axum-api"));
    // Logs share the output with the line these tests look for.
    command.env("RUST_LOG", "off").env_remove("HOST");
    command
}

/// The address of the empty database that sqlx made for one test.
fn address_of(pool: &PgPool) -> String {
    let base = std::env::var("DATABASE_URL").unwrap();
    let options: PgConnectOptions = PgConnectOptions::clone(&pool.connect_options());
    let (server, _) = base.rsplit_once('/').unwrap();
    format!("{server}/{}", options.get_database().unwrap())
}

#[sqlx::test(migrations = false)]
async fn todos_survive_a_crash(pool: PgPool) {
    let database = address_of(&pool);

    let first = Server::start(&database);
    let created: Value = ureq::post(format!("{}/todos", first.url))
        .send_json(json!({ "title": "Still here tomorrow" }))
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    drop(first);

    let second = Server::start(&database);
    let id = &created["todo"]["id"];
    let read: Value = ureq::get(format!("{}/todos/{id}", second.url))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(read, created);
}

#[test]
fn says_what_is_wrong_with_the_settings() {
    for (name, value, problem) in [
        ("DATABASE_URL", "nonsense", "isn't a Postgres address"),
        (
            "DATABASE_URL",
            "postgres://nobody@127.0.0.1:1/none",
            "the database didn't answer",
        ),
        ("PORT", "banana", "PORT can't be \"banana\""),
        ("HOST", "banana", "HOST can't be \"banana\""),
    ] {
        let output = program().env(name, value).output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{name}={value}");
        assert!(said.contains(problem), "{name}={value} said: {said}");
    }
}
