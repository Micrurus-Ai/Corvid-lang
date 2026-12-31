//! A picture a caller may leave out, and a list of pictures, reach the
//! model as pictures, the same way on the interpreter and in a built
//! program. They were placed in the prompt's text as their records, each
//! file whole in base64: the model saw no picture, and the text was paid
//! for.
//!
//! One program asks with a picture, with none, and with two of a list. A
//! fake model keeps every request.

use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==";

const PROGRAM: &str = r#"import "std:io" use PromptImage, io_read_image

prompt report(text: String, photo: Option<PromptImage>) -> String:
    "Report {text} with {photo}."

prompt compare(photos: List<PromptImage> where len_between(0, 4)) -> String:
    system: "You compare rooms."
    user: "Compare {photos}."

agent main() -> String:
    return match io_read_image("photo.png"):
        Ok(photo) -> report("a leak", Some(photo)) + report("a noise", None) + compare([photo, photo]) + compare([])
        Err(message) -> message
"#;

const KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CORVID_CONFIG", "CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM"];

async fn chat(State(seen): State<Arc<Mutex<Vec<Value>>>>, Json(request): Json<Value>) -> Json<Value> {
    seen.lock().unwrap().push(request["messages"].clone());
    Json(json!({"choices": [{"message": {"role": "assistant", "content": "seen."}}]}))
}

fn run(command: &mut Command, project: &Path, model: &str) -> Output {
    command.current_dir(project).stdin(Stdio::null()).env("CORVID_IO_ROOT", project).env("CORVID_MODEL", model).env("OPENAI_COMPAT_API_KEY", "").env("NO_PROXY", "127.0.0.1");
    for key in KEYS {
        command.env_remove(key);
    }
    command.output().unwrap()
}

/// A user's message as the model is sent it: its text, then its pictures.
fn asked(text: &str, pictures: usize) -> Value {
    if pictures == 0 {
        return json!({"role": "user", "content": text});
    }
    let picture = json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{PNG}")}});
    let mut parts = vec![json!({"type": "text", "text": text})];
    parts.extend(std::iter::repeat(picture).take(pictures));
    json!({"role": "user", "content": parts})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_left_out_and_a_list_of_pictures_are_sent_alike_on_both_engines() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().route("/v1/chat/completions", post(chat)).with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = format!("openai-compat:http://{}/v1:vision", listener.local_addr().unwrap());
    let server = tokio::spawn(async { axum::serve(listener, app).await.unwrap() });

    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("photo.png"), include_bytes!("fixtures/prompt_pixel.png")).unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");
    let built = Command::new(corvid).args(["build", "main.cor"]).current_dir(project).output().unwrap();
    assert!(built.status.success(), "build: {}{}", String::from_utf8_lossy(&built.stdout), String::from_utf8_lossy(&built.stderr));

    let rooms = json!({"role": "system", "content": "You compare rooms."});
    let expected = json!([
        [asked("Report \"a leak\" with [image].", 1)],
        [asked("Report \"a noise\" with null.", 0)],
        [rooms, asked("Compare [image], [image].", 2)],
        [rooms, asked("Compare [].", 0)],
    ]);
    let mut interpreter = Command::new(corvid);
    interpreter.args(["run", "--target", "interp", "main.cor"]);
    let binary = Command::new(project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" }));
    for (engine, mut command) in [("corvid run", interpreter), ("the built program", binary)] {
        let (project, model) = (project.to_path_buf(), model.clone());
        let ran = tokio::task::spawn_blocking(move || run(&mut command, &project, &model)).await.unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        assert!(ran.status.success() && said.contains("seen.seen.seen.seen."), "{engine}: {said}");
        let mut sent = Value::Array(seen.lock().unwrap().drain(..).collect());
        // A message alone may be sent as the prompt itself.
        assert_eq!(sent.as_array().unwrap().len(), 4, "{engine}: {sent:#}");
        assert_eq!(sent.take(), expected, "{engine}");
    }
    server.abort();
}
