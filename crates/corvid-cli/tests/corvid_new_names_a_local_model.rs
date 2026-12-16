//! `corvid new` names a local model in the new project when Ollama is
//! running on this computer, and the message for a question nobody
//! recorded offers the line
//! (`docs/proposals/a-local-model-answers-what-nobody-recorded.md`).
//!
//! Five AI testers building applications with no key found the AI step
//! answered recorded questions only. A model on the developer's own
//! computer can answer the rest, and a newcomer should not have to know
//! how to wire it. Finding a model writes a line they can read; it never
//! makes Corvid use one unseen.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"];

/// Nothing listens here, so no local model is found.
const NOTHING_LISTENING: &str = "http://127.0.0.1:1";

/// A stand-in for Ollama that lists one model, for as many requests as come.
fn ollama_with(model: &'static str) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            // Read the whole request before answering, as a server does.
            let mut request = Vec::new();
            let mut buffer = [0u8; 2048];
            while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => request.extend_from_slice(&buffer[..read]),
                }
            }
            let body = serde_json::json!({ "models": [{ "name": model }] }).to_string();
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    address
}

fn corvid(dir: &Path, ollama: &str, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir).args(args).env("OLLAMA_BASE_URL", ollama);
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn a_new_project_names_the_local_model_it_found_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let made = corvid(dir.path(), &ollama_with("llama3.2:latest"), &["new", "shelf"]);
    let printed = said(&made);
    assert!(made.status.success(), "{printed}");
    assert!(printed.contains("A local model is running here (ollama:llama3.2:latest)"), "{printed}");
    assert!(printed.contains("see `unrecorded` in corvid.toml") && printed.contains("Recorded answers are still used first"), "{printed}");

    let toml = std::fs::read_to_string(dir.path().join("shelf").join("corvid.toml")).unwrap();
    assert!(toml.contains("answers = \"recorded\"\n"), "{toml}");
    assert!(toml.contains("\nunrecorded = \"ollama:llama3.2:latest\"\n"), "{toml}");

    // The project it made is one Corvid accepts.
    let checked = corvid(&dir.path().join("shelf"), NOTHING_LISTENING, &["check"]);
    assert!(checked.status.success(), "{}", said(&checked));
}

#[test]
fn with_no_local_model_the_line_is_a_comment_and_nothing_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let made = corvid(dir.path(), NOTHING_LISTENING, &["new", "shelf"]);
    let printed = said(&made);
    assert!(made.status.success(), "{printed}");
    assert!(!printed.contains("local model"), "{printed}");

    let toml = std::fs::read_to_string(dir.path().join("shelf").join("corvid.toml")).unwrap();
    assert!(toml.contains("# unrecorded = \"ollama:llama3.2\""), "the way to do it is shown: {toml}");
    assert!(!toml.lines().any(|line| line.starts_with("unrecorded")), "no model is named: {toml}");

    // The new project runs with no key and no model, as before.
    let ran = corvid(&dir.path().join("shelf"), NOTHING_LISTENING, &["run"]);
    assert!(ran.status.success(), "{}", said(&ran));
}

/// The message for a question nobody recorded gives the line to paste, how
/// to record, and, when a model is running here, the line that lets it
/// answer. It does not use the model: the project has not named one.
#[test]
fn a_question_nobody_recorded_is_offered_the_local_model_that_is_running() {
    let dir = tempfile::tempdir().unwrap();
    assert!(corvid(dir.path(), NOTHING_LISTENING, &["new", "shelf"]).status.success());
    let project = dir.path().join("shelf");
    let source = "prompt label(item: String) -> String:\n    \"Label this item: {item}\"\n\nagent main() -> String:\n    return label(\"a kayak\")\n";
    std::fs::write(project.join("src").join("main.cor"), source).unwrap();

    let refused = corvid(&project, &ollama_with("llama3.2:latest"), &["run", "--target", "interp"]);
    let printed = said(&refused);
    assert!(!refused.status.success(), "no model was named, so nothing answered: {printed}");
    assert!(printed.contains("has no recorded answer"), "{printed}");
    assert!(printed.contains("Or let a local model answer new questions") && printed.contains("unrecorded = \"ollama:llama3.2:latest\""), "{printed}");

    let plain = said(&corvid(&project, NOTHING_LISTENING, &["run", "--target", "interp"]));
    assert!(plain.contains("has no recorded answer") && !plain.contains("local model"), "{plain}");
}
