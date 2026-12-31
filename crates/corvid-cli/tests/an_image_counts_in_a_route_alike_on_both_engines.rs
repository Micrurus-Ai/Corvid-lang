//! A prompt's images count in the estimate that picks its model, the same
//! way on the interpreter and in a built program
//! (`docs/proposals/a-prompts-images-count-in-its-cost-estimate.md`).
//!
//! Two declared models meet the prompts' `requires: vision`. `gpt-4o-mini`
//! is cheaper per token, but it counts one image at up to 48,169 tokens,
//! where `gpt-4o` counts it at 1,445. So a prompt that sends only text is
//! answered by the smaller model, and one that sends a picture by the larger,
//! which is cheaper for the whole request. Before, the estimate counted the
//! text alone, and both prompts went to the smaller model. Each engine
//! records its choices in its trace, and both record the same ones, with the
//! same estimates.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

const PROGRAM: &str = r#"import "std:io" use PromptImage, io_read_image

model small:
    provider: openai
    name: "gpt-4o-mini"
    capability: vision
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60

model large:
    provider: openai
    name: "gpt-4o"
    capability: vision
    input_cost_per_million: $2.50
    output_cost_per_million: $10

prompt describe(photo: PromptImage) -> String:
    requires: vision
    with max_tokens 50
    "Say what is in {photo}."

prompt describe_if_sent(photo: Option<PromptImage>) -> String:
    requires: vision
    with max_tokens 50
    "Say what is in {photo}."

prompt describe_all(photos: List<PromptImage>) -> String:
    requires: vision
    with max_tokens 50
    "Say what is in {photos}."

prompt summarize(text: String) -> String:
    requires: vision
    with max_tokens 50
    "Summarize {text}."

agent main() -> String:
    words = summarize("a cat")
    return match io_read_image("photo.png"):
        Ok(photo) -> words + " / " + describe(photo) + describe_if_sent(Some(photo)) + describe_if_sent(None) + describe_all([photo, photo]) + describe_all([])
        Err(message) -> message
"#;

/// The model each prompt was given and the estimate it was chosen at, in
/// the order the run chose them, from the run's trace.
fn choices(project: &Path) -> Vec<(String, String, f64)> {
    let traces = project.join("target").join("trace");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&traces).unwrap_or_else(|err| panic!("no trace at {}: {err}", traces.display())) {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for line in text.lines() {
            let event: Value = serde_json::from_str(line).unwrap();
            if event["kind"] == "model_selected" {
                found.push((
                    event["prompt"].as_str().unwrap().to_string(),
                    event["model"].as_str().unwrap().to_string(),
                    event["cost_estimate"].as_f64().unwrap(),
                ));
            }
        }
    }
    found
}

fn run_on(target: &str) -> Vec<(String, String, f64)> {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("photo.png"), include_bytes!("fixtures/prompt_pixel.png")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["run", "--target", target, "main.cor"])
        .current_dir(project)
        .stdin(Stdio::null())
        .env("CORVID_IO_ROOT", project)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "seen");
    for key in ["CORVID_CONFIG", "CORVID_MODEL", "CORVID_ANSWERS", "OPENAI_API_KEY"] {
        command.env_remove(key);
    }
    let output = command.output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the {target} run: {said}");
    assert!(said.contains("seen / seen"), "the {target} run: {said}");
    choices(project)
}

#[test]
fn an_image_counts_in_a_route_alike_on_both_engines() {
    let interpreted = run_on("interp");
    let native = run_on("native");
    assert_eq!(native, interpreted, "both engines choose the same models at the same estimates");

    let model_of = |prompt: &str| interpreted.iter().find(|(name, _, _)| name == prompt).map(|(_, model, _)| model.as_str());
    assert_eq!(model_of("summarize"), Some("small"), "text alone goes to the model cheaper per token: {interpreted:?}");
    assert_eq!(model_of("describe"), Some("large"), "a picture goes to the model cheaper for the picture: {interpreted:?}");

    // A picture that may be left out counts when it is sent, and a list
    // counts each of its own.
    let models_of = |prompt: &str| interpreted.iter().filter(|(name, _, _)| name == prompt).map(|(_, model, _)| model.as_str()).collect::<Vec<_>>();
    assert_eq!(models_of("describe_if_sent"), ["large", "small"], "sent, then left out: {interpreted:?}");
    assert_eq!(models_of("describe_all"), ["large", "small"], "two pictures, then none: {interpreted:?}");

    // `describe` is estimated with its picture at `gpt-4o`'s ceiling.
    let (_, _, estimate) = interpreted.iter().find(|(name, _, _)| name == "describe").unwrap();
    let text = corvid_runtime::estimate_tokens("Say what is in [image].") as f64;
    let expected = (text + 1_445.0) * 2.50 / 1e6 + 50.0 * 10.0 / 1e6;
    assert!((estimate - expected).abs() < 1e-9, "estimate {estimate}, expected {expected}");
}
