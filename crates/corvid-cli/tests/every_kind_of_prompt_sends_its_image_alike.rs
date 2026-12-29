//! A prompt that asks several models, works in stages, checks itself, calls
//! functions or streams its answer sends its picture the same way on the
//! interpreter and in a built program.
//!
//! `corvid build` refused each of these with an image parameter before.
//! They all attach it by the one rule a plain prompt does
//! (`MessageSegments::attach_images`): to every member of an ensemble, at
//! every progressive stage, in a function call's request, to an
//! adversarial check's proposer, to a streamed answer's request, and to the
//! stronger model a weak streamed answer is escalated to, with what the
//! answer so far adds as one more message. Both engines run one program
//! against the stand-in model, which writes each request it is sent with
//! the images on each message; the two lists are the same.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"import "std:io" use PromptImage, io_read_image

model a:
    temperature: 0.1

model b:
    temperature: 0.5

model careful:
    temperature: 0.9

prompt voted(photo: PromptImage) -> String:
    ensemble [a, b] vote majority
    "Vote on {photo}."

prompt staged(photo: PromptImage) -> String:
    progressive:
        a below 0.80
        b
    "Stage {photo}."

prompt propose_caption(photo: PromptImage) -> String:
    "Propose a caption for {photo}."

prompt critique(proposed: String) -> String:
    "Flaws in: {proposed}"

type Verdict:
    contradiction: Bool
    rationale: String

prompt settle(proposed: String, flaws: String) -> Verdict:
    "Settle {proposed} against {flaws}"

prompt checked(photo: PromptImage) -> Verdict:
    adversarial:
        propose: propose_caption
        challenge: critique
        adjudicate: settle
    "Check it"

prompt with_tools(photo: PromptImage, count: (String) -> Int) -> String:
    "Count what is in {photo}."

prompt told(photo: PromptImage) -> Stream<String>:
    "Tell me about {photo}."

prompt retold(photo: PromptImage) -> Stream<String>:
    with min_confidence 0.7
    with escalate_to careful
    "Retell {photo}."

agent streamed(photo: PromptImage) -> String:
    text = ""
    for piece in told(photo):
        text = text + piece
    for piece in retold(photo):
        text = text + piece
    return text

calc letters(word: String) -> Int:
    return word.length()

agent main() -> String:
    return match io_read_image("photo.png"):
        Ok(photo) -> voted(photo) + " " + staged(photo) + " " + checked(photo).rationale + " " + with_tools(photo, letters) + " " + streamed(photo)
        Err(message) -> message
"#;

const REPLIES: &str = r#"{"voted": "two", "staged": "three", "propose_caption": "a pixel", "critique": "too small", "settle": {"contradiction": false, "rationale": "fine"}, "with_tools": "one", "told": "four", "retold": "five"}"#;

/// The first model is unsure of `retold`, so its answer is escalated.
const CONFIDENCE: &str = r#"{"retold@a": 0.3}"#;

const KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CORVID_CONFIG", "CORVID_ANSWERS"];

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// Runs `command` in `project` against the stand-in model, which writes each
/// request to `requests`.
fn run(command: &mut Command, project: &Path, requests: &Path) -> Output {
    command
        .current_dir(project)
        .stdin(Stdio::null())
        .env("CORVID_IO_ROOT", project)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", REPLIES)
        .env("CORVID_TEST_MOCK_LLM_CONFIDENCE", CONFIDENCE)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", requests);
    for key in KEYS {
        command.env_remove(key);
    }
    // The adversarial check's stages name no model of their own.
    command.env("CORVID_MODEL", "a");
    command.output().unwrap()
}

/// The requests the stand-in model was sent, in a fixed order: an
/// ensemble's members are asked at once, so they arrive in any order.
fn requests(path: &Path) -> Vec<Value> {
    let mut sent: Vec<Value> = std::fs::read_to_string(path)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: Value = serde_json::from_str(line).unwrap();
            serde_json::json!({ "prompt": request["prompt"], "model": request["model"], "rendered": request["rendered"], "messages": request["messages"] })
        })
        .collect();
    sent.sort_by_key(|request| request.to_string());
    sent
}

#[test]
fn every_kind_of_prompt_sends_its_image_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("photo.png"), include_bytes!("fixtures/prompt_pixel.png")).unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");

    let interpreted_log = project.join("interpreted.jsonl");
    let interpreted = run(Command::new(corvid).args(["run", "--target", "interp", "main.cor"]), project, &interpreted_log);
    assert!(interpreted.status.success(), "corvid run: {}", said(&interpreted));

    let built = Command::new(corvid).args(["build", "--for-tests", "main.cor"]).current_dir(project).output().unwrap();
    assert!(built.status.success(), "build: {}", said(&built));
    let binary = project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let native_log = project.join("native.jsonl");
    let native = run(&mut Command::new(binary), project, &native_log);
    assert!(native.status.success(), "the built program: {}", said(&native));
    assert_eq!(String::from_utf8_lossy(&native.stdout), String::from_utf8_lossy(&interpreted.stdout), "both engines answer alike");

    let on_the_interpreter = requests(&interpreted_log);
    let in_native_code = requests(&native_log);
    assert_eq!(in_native_code, on_the_interpreter, "both engines send the same requests");

    // Every request of a prompt that takes the picture carries it; the
    // adversarial check's later stages, which take text, carry none.
    let carries_the_picture = |request: &Value| request["messages"].as_array().is_some_and(|messages| messages.iter().any(|message| message["images"].is_array()));
    for request in &on_the_interpreter {
        let prompt = request["prompt"].as_str().unwrap_or_default();
        let takes_the_picture = !matches!(prompt, "critique" | "settle");
        assert_eq!(carries_the_picture(request), takes_the_picture, "{prompt}: {request:#}");
    }
    let asked = |prompt: &str| on_the_interpreter.iter().filter(|request| request["prompt"] == prompt).count();
    assert_eq!(asked("voted"), 2, "each member of the ensemble is asked");
    assert!(asked("staged") >= 1 && asked("with_tools") >= 1 && asked("propose_caption") == 1 && asked("told") == 1, "{on_the_interpreter:#?}");

    // The weak streamed answer is escalated: the stronger model is sent the
    // picture, and what the answer so far adds as the last message.
    let retold: Vec<&Value> = on_the_interpreter.iter().filter(|request| request["prompt"] == "retold").collect();
    assert_eq!(retold.len(), 2, "{retold:#?}");
    let escalated = retold.iter().find(|request| request["model"] == "careful").expect("the stronger model is asked");
    let messages = escalated["messages"].as_array().unwrap();
    assert!(messages.len() >= 2 && messages.last().unwrap()["images"].is_null(), "{escalated:#}");
}
