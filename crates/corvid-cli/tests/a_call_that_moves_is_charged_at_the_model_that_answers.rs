//! What a call costs when the model it is sent to fails and `corvid.toml`
//! moves it to another (`fall_back_to`), on the interpreter and in a built
//! program: the models are tried in the order written, each once, a call
//! that failed is not charged, and the answer is charged at the price of
//! the model that gave it. So a `@budget` stops both engines at the same
//! amount.
//!
//! The program is compiled with no `corvid.toml`, as one whose deployment
//! names another file is (`CORVID_CONFIG`): the compiler could not see
//! where its calls move, and the run's own budget holds it.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// Every call takes a thousand tokens in and a hundred out.
const PROGRAM: &str = r#"model small:
    input_cost_per_million: $1
    output_cost_per_million: $5
    max_tokens: 100

prompt ask() -> String:
    route:
        _ -> small
    "Ask."

@budget(BUDGET)
agent asked() -> String:
    return ask()

agent main() -> String:
    return asked()
"#;

/// A call on `small` costs $0.0015, on `middle` $0.003 and on `large`
/// $0.015. `large` could move back to `small`, and a moved call never does.
const DEPLOYED: &str = r#"[llm.models.small]
fall_back_to = ["middle", "large"]

[llm.models.middle]
input_cost_per_million = "$2"
output_cost_per_million = "$10"

[llm.models.large]
input_cost_per_million = "$10"
output_cost_per_million = "$50"
fall_back_to = ["small"]
"#;

const KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CORVID_ANSWERS"];

/// One run: whether it succeeded, what it said, and the models asked.
#[derive(Debug, PartialEq)]
struct Ran {
    ok: bool,
    said: String,
    asked: Vec<String>,
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn run(mut command: Command, project: &Path, fails: &str) -> Ran {
    let log = project.join("requests.jsonl");
    let _ = std::fs::remove_file(&log);
    for key in KEYS {
        command.env_remove(key);
    }
    let output = command
        .current_dir(project)
        .stdin(Stdio::null())
        .env("CORVID_CONFIG", project.join("deployed.toml"))
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "answered")
        .env("CORVID_TEST_MOCK_LLM_TOKENS", "1000,100")
        .env("CORVID_TEST_MOCK_LLM_FAILS", fails)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &log)
        .output()
        .unwrap();
    let asked = std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["model"].as_str().unwrap_or_default().to_string())
        .collect();
    Ran { ok: output.status.success(), said: text(&output), asked }
}

/// The program with this budget, on the interpreter and built, where the
/// models in `fails` answer nothing.
fn on_both_engines(budget: &str, fails: &str) -> [Ran; 2] {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("main.cor"), PROGRAM.replace("BUDGET", budget)).unwrap();
    std::fs::write(project.join("deployed.toml"), DEPLOYED).unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");
    let mut interpreter = Command::new(corvid);
    interpreter.args(["run", "--target", "interp", "main.cor"]);
    let built = Command::new(corvid).args(["build", "--for-tests", "main.cor"]).current_dir(project).output().unwrap();
    assert!(built.status.success(), "build: {}", text(&built));
    let binary = project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    [run(interpreter, project, fails), run(Command::new(binary), project, fails)]
}

#[test]
fn a_moved_call_is_charged_at_the_model_that_answered_on_both_engines() {
    // Exactly what `large` charges: the two calls that failed cost nothing.
    for ran in on_both_engines("$0.015", r#"["small", "middle"]"#) {
        assert!(ran.ok && ran.said.contains("answered"), "{ran:#?}");
        assert_eq!(ran.asked, ["small", "middle", "large"], "in the order written, each once");
    }
    // Under it, the budget stops the run, though `small` would have fitted.
    for ran in on_both_engines("$0.0149", r#"["small", "middle"]"#) {
        assert!(!ran.ok && ran.said.contains("budget") && ran.said.contains("0.015"), "{ran:#?}");
    }
}

#[test]
fn a_call_no_model_answers_fails_and_goes_no_further_on_both_engines() {
    for ran in on_both_engines("$0.0149", r#"["small", "middle", "large"]"#) {
        assert!(!ran.ok && ran.said.contains("is not answering") && !ran.said.contains("exceeded"), "{ran:#?}");
        assert_eq!(ran.asked, ["small", "middle", "large"], "`large`'s own fallback is not followed");
    }
}
