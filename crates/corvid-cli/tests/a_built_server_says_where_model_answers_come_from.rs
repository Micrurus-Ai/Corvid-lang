//! A server whose program asks a model says at start where the answers
//! come from: a model, a model whose key is missing, or none set and what
//! to set. The built server says it in `corvid serve`'s words, from the
//! same `model_answers_line`, so an operator reads the same line from
//! either.

mod serve_support;

use std::io::BufRead;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY"];

const MAIN: &str = r#"traces: none

prompt summarize(notes: String) -> String:
    """
    Summarize: {notes}
    """

server notes_app:
    route GET "/summary" -> json String:
        return summarize("Buy milk.")
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    dir
}

fn clean(command: &mut Command) -> &mut Command {
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command
        .env_remove("CORVID_MODEL")
        .env_remove("CORVID_RECORDED_ANSWERS_DIR")
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_SERVE_DATA_DIR")
        .env_remove("CORVID_SERVE_STATE")
}

/// The line `command` prints at start about where model answers come from.
fn model_line(command: &mut Command) -> String {
    let mut child = Running(command.stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("start the server"));
    let lines = std::io::BufReader::new(child.0.stdout.take().unwrap()).lines();
    // A server that never says it runs on, so its lines are read with a
    // deadline.
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            if said.send(line).is_err() {
                return;
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    while let Ok(line) = heard.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if line.contains("model calls") || line.contains("no model is set") {
            return line;
        }
    }
    panic!("the server did not say where model answers come from")
}

fn serve() -> (tempfile::TempDir, Command) {
    let dir = project();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    (dir, command)
}

#[test]
fn a_built_server_with_no_model_set_says_so_as_corvid_serve_does() {
    let (_served, mut serve) = serve();
    let serve_says = model_line(clean(&mut serve));
    assert!(serve_says.contains("no model is set") && serve_says.contains("CORVID_MODEL"), "{serve_says}");

    let built = project();
    let built_says = model_line(clean(&mut serve_support::built_server(built.path())));
    assert_eq!(built_says, serve_says);
}

#[test]
fn a_built_server_names_its_model_and_the_missing_key_as_corvid_serve_does() {
    let (_served, mut serve) = serve();
    let serve_says = model_line(clean(&mut serve).env("CORVID_MODEL", "claude-opus-5-5"));
    assert!(serve_says.contains("model calls go to claude-opus-5-5") && serve_says.contains("is not set"), "{serve_says}");

    let built = project();
    let built_says = model_line(clean(&mut serve_support::built_server(built.path())).env("CORVID_MODEL", "claude-opus-5-5"));
    assert_eq!(built_says, serve_says);
}

#[test]
fn a_built_server_given_recorded_answers_says_it_answers_from_them() {
    let built = project();
    let answers = built.path().join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    let built_says = model_line(clean(&mut serve_support::built_server(built.path())).env("CORVID_RECORDED_ANSWERS_DIR", &answers));
    assert_eq!(built_says, format!("  model calls answered from recorded answers ({})", answers.display()));

    // Left behind when the server was copied, which is said at start.
    std::fs::remove_dir(&answers).unwrap();
    let built_says = model_line(clean(&mut serve_support::built_server(built.path())).env("CORVID_RECORDED_ANSWERS_DIR", &answers));
    assert!(built_says.contains("there is no such folder, so no question has a recorded answer"), "{built_says}");
}
