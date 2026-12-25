//! An action that can reach `ask` or `choose`, here through an agent of
//! another module, is refused before it runs (E0747): by `corvid check`, by
//! `corvid serve` before it starts, and by `corvid build`, with the same
//! sentence. A program run at a terminal may still ask
//! (`docs/proposals/a-served-action-cannot-ask-a-terminal.md`).

use std::path::Path;
use std::process::{Command, Output, Stdio};

const MAIN: &str = r#"import "./helpers" as helpers

action sort_ticket(text: String) -> String requires anyone:
    return text + helpers.pick_team()

server app:
    route GET "/healthz-team" -> json String:
        return "ok"

traces: none
"#;

const HELPERS: &str = r#"public agent pick_team() -> String:
    return ask("Which team?", String)
"#;

const REFUSAL: &str = "action `sort_ticket` asks a person at the terminal (`sort_ticket` → `helpers.pick_team` → `ask`), and no one can answer: a request's caller is at a page or a client, not at the server's terminal";

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(args)
        .current_dir(dir)
        .env("CORVID_CSRF_SECRET", "a-test-secret-that-is-long-enough-to-pass-32")
        .stdin(Stdio::null())
        .output()
        .expect("corvid runs")
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    std::fs::write(dir.path().join("helpers.cor"), HELPERS).unwrap();
    dir
}

fn assert_refused(output: &Output, by: &str) {
    assert!(!output.status.success(), "{by} refuses the program: {}", said(output));
    let text = said(output);
    assert!(text.contains("E0747") && text.contains(REFUSAL), "{by} names the action, the way to the question and why: {text}");
    assert!(text.contains("take the answer as an input"), "{by} says what to do: {text}");
}

#[test]
fn check_serve_and_build_refuse_an_action_that_asks_with_one_sentence() {
    let dir = project();
    assert_refused(&corvid(dir.path(), &["check", "main.cor"]), "corvid check");
    // Refused before it listens, so it never waits for a request.
    assert_refused(&corvid(dir.path(), &["serve", "main.cor", "--listen", "127.0.0.1:0"]), "corvid serve");
    assert_refused(&corvid(dir.path(), &["build", "main.cor", "--target=server"]), "corvid build");
}

#[test]
fn a_program_run_at_a_terminal_still_asks() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), "agent main() -> String:\n    return ask(\"Your name?\", String)\n").unwrap();
    let checked = corvid(dir.path(), &["check", "main.cor"]);
    assert!(checked.status.success(), "{}", said(&checked));
}
