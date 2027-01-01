//! An answer to a prompt that sends pictures is recorded and served offline,
//! on the interpreter and in a built program. Its line names each picture by
//! the SHA-256 of its file, so another picture is another question, never
//! answered with the first one's answer. Such a prompt was refused by name:
//! nobody could test it without a model.
//!
//! The same run holds a prompt of several messages, whose recorded answer
//! was written under one key and looked for under another, so
//! `corvid run --live --record` recorded an answer no run then found.

use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const PROGRAM: &str = r#"import "std:io" use PromptImage, io_read_image

prompt describe(photo: PromptImage) -> String:
    "Describe {photo}."

prompt compare(photos: List<PromptImage> where len_between(0, 4)) -> String:
    system: "You compare rooms."
    user: "Compare {photos}."

prompt greet(name: String) -> String:
    system: "You greet people."
    user: "Greet {name}."

agent main() -> String:
    return match io_read_image("photo.png"):
        Ok(photo) -> describe(photo) + " " + compare([photo, photo]) + " " + greet("Ana")
        Err(message) -> message
"#;

/// The SHA-256 of `fixtures/prompt_pixel.png`, worked out here and not taken from Corvid.
fn hash_of(file: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(file).iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn chat(State(asked): State<Arc<AtomicUsize>>, Json(_): Json<Value>) -> Json<Value> {
    let number = asked.fetch_add(1, Ordering::SeqCst) + 1;
    Json(json!({"choices": [{"message": {"role": "assistant", "content": format!("answer {number}")}}]}))
}

/// `corvid ARGS` in `project`; whether it succeeded and all it said.
fn corvid(project: &Path, args: &[&str], model: Option<&str>) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(project).stdin(Stdio::null()).env("CORVID_IO_ROOT", project).env("OPENAI_COMPAT_API_KEY", "").env("NO_PROXY", "127.0.0.1");
    for key in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CORVID_CONFIG", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL"] {
        command.env_remove(key);
    }
    if let Some(model) = model {
        command.env("CORVID_MODEL", model);
    }
    let ran = command.output().unwrap();
    (ran.status.success(), format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_about_pictures_is_recorded_and_served_offline() {
    let asked = Arc::new(AtomicUsize::new(0));
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(asked.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:vision", listener.local_addr().unwrap());
    let server = tokio::spawn(async { axum::serve(listener, app).await.unwrap() });
    tokio::task::spawn_blocking(move || {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path();
        let picture = include_bytes!("fixtures/prompt_pixel.png");
        std::fs::write(project.join("main.cor"), PROGRAM).unwrap();
        std::fs::write(project.join("corvid.toml"), "name = \"rooms\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
        std::fs::write(project.join("photo.png"), picture).unwrap();

        // With no answer, the message has the line to paste, picture and all.
        let hash = hash_of(picture);
        let (ran, said) = corvid(project, &["run", "--target", "interp", "main.cor"], None);
        assert!(!ran && said.contains("It sent a picture") && said.contains(&format!(r#""images":["{hash}"],"answer":"#)), "{said}");

        let (ran, said) = corvid(project, &["run", "--target", "interp", "--live", "--record", "main.cor"], Some(&model));
        assert!(ran && said.contains("answer 1 answer 2 answer 3") && said.contains("recorded 3 model answer(s)"), "{said}");
        let kept = std::fs::read_to_string(project.join("answers/compare.jsonl")).unwrap();
        assert!(kept.contains(&format!(r#""images":["{hash}","{hash}"]"#)), "{kept}");

        for target in ["interp", "native"] {
            let (ran, said) = corvid(project, &["run", "--target", target, "main.cor"], None);
            assert!(ran && said.contains("answer 1 answer 2 answer 3"), "on {target}: {said}");
        }
        assert_eq!(asked.load(Ordering::SeqCst), 3, "the model was asked while recording and never after");

        // Another picture: the same words, and no answer. A PNG may hold more
        // after its end, so this is a picture still.
        let mut other = picture.to_vec();
        other.push(0);
        std::fs::write(project.join("photo.png"), &other).unwrap();
        for target in ["interp", "native"] {
            let (ran, said) = corvid(project, &["run", "--target", target, "main.cor"], None);
            assert!(!ran && said.contains("`describe` has no recorded answer") && said.contains(&hash_of(&other)), "on {target}: {said}");
        }
    })
    .await
    .unwrap();
    server.abort();
}
