//! A prompt that takes an image sends it to the model the same way on the
//! interpreter and in a built program
//! (`docs/proposals/a-built-program-sends-an-image.md`).
//!
//! One program reads a picture and asks a vision model about it. `corvid
//! run` and the binary `corvid build` makes are each pointed at one fake
//! model, which keeps every request. Both send the same messages: the text
//! with `[image]` where the picture is, and the picture as an image part on
//! the user's message, never its data in the text. The first answer does
//! not decode, so each engine retries once, and the retry still carries
//! the picture, with the retry's text as a user message after it.

use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==";

const PROGRAM: &str = r#"import "std:io" use PromptImage, io_read_image

type Caption:
    label: String

prompt describe(photo: PromptImage) -> Caption:
    with repair 1
    "Please describe {photo}."

agent main() -> String:
    return match io_read_image("photo.png"):
        Ok(photo) -> describe(photo).label
        Err(message) -> message
"#;

const KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CORVID_CONFIG", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM"];

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// The fake model: every request is kept, and every first request of a
/// pair is answered with JSON that is not a `Caption`, so each engine retries.
async fn chat(State(seen): State<Arc<Mutex<Vec<Value>>>>, Json(request): Json<Value>) -> Json<Value> {
    let count = {
        let mut seen = seen.lock().unwrap();
        seen.push(request);
        seen.len()
    };
    let answer = if count % 2 == 1 { json!({"title": "no label"}).to_string() } else { json!({"label": "one pixel"}).to_string() };
    Json(json!({"choices": [{"message": {"role": "assistant", "content": answer}}]}))
}

fn run(command: &mut Command, project: &Path, model: &str) -> Output {
    command.current_dir(project).stdin(Stdio::null()).env("CORVID_IO_ROOT", project).env("CORVID_MODEL", model).env("OPENAI_COMPAT_API_KEY", "").env("NO_PROXY", "127.0.0.1");
    for key in KEYS {
        command.env_remove(key);
    }
    command.output().unwrap()
}

/// The messages a request sent, as each engine's adapter wrote them.
fn messages(request: &Value) -> Value {
    request["messages"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_prompt_sends_its_image_alike_on_both_engines() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async { axum::serve(listener, app).await.unwrap() });
    let model = format!("openai-compat:{base}/v1:vision");

    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("photo.png"), include_bytes!("fixtures/prompt_pixel.png")).unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");

    let project_path = project.to_path_buf();
    let model_name = model.clone();
    let interpreted = tokio::task::spawn_blocking(move || run(Command::new(corvid).args(["run", "--target", "interp", "main.cor"]), &project_path, &model_name)).await.unwrap();
    assert!(interpreted.status.success(), "corvid run: {}", said(&interpreted));
    assert!(String::from_utf8_lossy(&interpreted.stdout).contains("one pixel"), "corvid run: {}", said(&interpreted));
    let on_the_interpreter: Vec<Value> = seen.lock().unwrap().drain(..).collect();

    let built = Command::new(corvid).args(["build", "main.cor"]).current_dir(project).output().unwrap();
    assert!(built.status.success(), "build: {}", said(&built));
    let binary = project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let project_path = project.to_path_buf();
    let native = tokio::task::spawn_blocking(move || run(&mut Command::new(binary), &project_path, &model)).await.unwrap();
    assert!(native.status.success(), "the built program: {}", said(&native));
    assert!(String::from_utf8_lossy(&native.stdout).contains("one pixel"), "the built program: {}", said(&native));
    let in_native_code: Vec<Value> = seen.lock().unwrap().drain(..).collect();
    server.abort();

    assert_eq!(on_the_interpreter.len(), 2, "the interpreter asks, then retries once: {on_the_interpreter:#?}");
    assert_eq!(in_native_code.len(), 2, "the built program asks, then retries once: {in_native_code:#?}");
    for (attempt, (interpreted, native)) in on_the_interpreter.iter().zip(&in_native_code).enumerate() {
        assert_eq!(messages(native), messages(interpreted), "attempt {attempt}: both engines send the same messages");
    }

    // What both sent: the text with `[image]` in the picture's place, and
    // the picture as an image part, never its data in the text.
    let first = &messages(&on_the_interpreter[0])[0];
    let parts = first["content"].as_array().expect("the user's message is text and an image");
    assert_eq!(parts[0]["text"], json!("Please describe [image]."));
    assert_eq!(parts[1]["image_url"]["url"], json!(format!("data:image/png;base64,{PNG}")));
    // The retry still carries the picture, with its own text after it.
    let retry = messages(&on_the_interpreter[1]);
    assert_eq!(retry[0], *first, "the retry resends the picture: {retry:#}");
    let retry = retry.as_array().unwrap();
    assert_eq!(retry.len(), 2, "the picture's message, then the retry's own: {retry:#?}");
    let added = retry[1]["content"].as_str().unwrap_or_default();
    assert!(added.starts_with("Your previous response was:"), "the retry adds only its own text: {added}");
    assert!(!added.contains("Please describe"), "the prompt's text is not sent a second time: {added}");
}
