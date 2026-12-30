//! The `max_tokens` each request carries, on the interpreter and in a built
//! program, and the limit the compile-time `@budget` bound counts for it.
//!
//! A limit is written on a prompt (`with max_tokens 50`) or on a model
//! (`max_tokens: 200`). One rule says which a request carries
//! (`corvid_ast::call_token_limit`), and the bound counts by it, so a budget
//! is never checked against a limit the request does not send. Both engines
//! run one program against the stand-in model, which writes the limit of
//! each request it is sent. The two lists are the same, they are the table
//! below, and each limit is the one the program's cost plan counts.

use corvid_types::effects::{CallModel, PlanStep, PromptCalls, UnknownKind};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// `small` and `tiny` declare a limit; `plain` declares none.
const PROGRAM: &str = r#"import "./shared.cor" use from_a_module

model small:
    max_tokens: 200

model tiny:
    max_tokens: 100

model plain:
    temperature: 0.5

prompt only_the_prompt() -> String:
    route:
        _ -> plain
    with max_tokens 50
    "only the prompt"

prompt only_the_model() -> String:
    route:
        _ -> small
    "only the model"

prompt both_smaller() -> String:
    route:
        _ -> small
    with max_tokens 50
    "both, the prompt's the smaller"

prompt both_larger() -> String:
    route:
        _ -> small
    with max_tokens 900
    "both, the prompt's the larger"

prompt neither() -> String:
    route:
        _ -> plain
    "neither"

prompt no_model_named() -> String:
    "no model named"

prompt routed(brief: Bool) -> String:
    route:
        brief -> tiny
        _ -> small
    "routed {brief}"

prompt rolled_out() -> String:
    rollout 100% tiny, else small
    "rolled out"

prompt voted() -> String:
    ensemble [small, tiny, plain] vote majority
    "voted"

prompt staged() -> String:
    progressive:
        small below 0.80
        tiny
    "staged"

prompt propose_it() -> String:
    route:
        _ -> small
    "propose"

prompt critique(proposed: String) -> String:
    route:
        _ -> tiny
    "flaws in {proposed}"

type Verdict:
    contradiction: Bool
    rationale: String

prompt settle(proposed: String, flaws: String) -> Verdict:
    with max_tokens 70
    "settle {proposed} against {flaws}"

prompt checked() -> Verdict:
    adversarial:
        propose: propose_it
        challenge: critique
        adjudicate: settle
    "check it"

prompt told() -> Stream<String>:
    route:
        _ -> small
    "told"

prompt retold() -> Stream<String>:
    with min_confidence 0.7
    with escalate_to tiny
    "retold"

prompt with_tools(count: (String) -> Int) -> String:
    route:
        _ -> small
    "with tools"

type Grade:
    good: Bool

prompt graded() -> Grade:
    route:
        _ -> small
    with repair 1
    "graded"

prompt graded_by_default() -> Grade:
    with repair 1
    "graded by default"

calc letters(word: String) -> Int:
    return word.length()

agent streamed() -> String:
    text = ""
    for piece in told():
        text = text + piece
    for piece in retold():
        text = text + piece
    return text

public agent main() -> String:
    one = only_the_prompt() + only_the_model() + both_smaller() + both_larger() + neither() + no_model_named()
    two = routed(true) + routed(false) + rolled_out() + voted() + staged() + checked().rationale
    three = streamed() + with_tools(letters) + from_a_module()
    if graded().good and graded_by_default().good:
        return one + two + three
    return "not good"
"#;

const SHARED: &str = r#"model elsewhere:
    max_tokens: 300

public prompt from_a_module() -> String:
    route:
        _ -> elsewhere
    "from a module"
"#;

const NONE: Option<u64> = None;

/// Every request the program sends: the prompt, the model it names (empty
/// where the prompt names none, so the default, `small`, answers it), and
/// the limit it carries.
const EXPECTED: &[(&str, &str, Option<u64>)] = &[
    ("both_larger", "small", Some(900)),
    ("both_smaller", "small", Some(50)),
    ("critique", "tiny", Some(100)),
    ("from_a_module", "elsewhere", Some(300)),
    ("graded", "small", Some(200)),
    ("graded", "small", Some(200)),
    ("graded_by_default", "small", NONE),
    ("graded_by_default", "small", NONE),
    ("neither", "plain", NONE),
    ("no_model_named", "small", NONE),
    ("only_the_model", "small", Some(200)),
    ("only_the_prompt", "plain", Some(50)),
    ("propose_it", "small", Some(200)),
    ("retold", "small", NONE),
    ("retold", "tiny", Some(100)),
    ("rolled_out", "tiny", Some(100)),
    ("routed", "small", Some(200)),
    ("routed", "tiny", Some(100)),
    ("settle", "small", Some(70)),
    ("staged", "small", Some(200)),
    ("staged", "tiny", Some(100)),
    ("told", "small", Some(200)),
    ("voted", "plain", NONE),
    ("voted", "small", Some(200)),
    ("voted", "tiny", Some(100)),
    ("with_tools", "small", Some(200)),
    ("with_tools", "small", Some(200)),
];

const REPLIES: &str = r#"{
    "settle": {"contradiction": false, "rationale": "fine"},
    "graded": [{"good": "maybe"}, {"good": true}],
    "graded_by_default": [{"good": "maybe"}, {"good": true}],
    "with_tools": [
        {"role": "assistant", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "count", "arguments": "{\"word\":\"blue\"}"}}]},
        "four"
    ]
}"#;

/// The first stage and the first streamed answer are unsure, so each goes
/// on to the next model.
const CONFIDENCE: &str = r#"{"staged@small": 0.3, "retold@small": 0.3}"#;

const KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY", "CORVID_CONFIG", "CORVID_ANSWERS"];

type Sent = (String, String, Option<u64>);

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// Runs `command` against the stand-in model, and answers every request it
/// was sent, in a fixed order: an ensemble's members are asked at once.
fn requests_of(command: &mut Command, project: &Path, log: &str) -> Vec<Sent> {
    let log = project.join(log);
    for key in KEYS {
        command.env_remove(key);
    }
    let output = command
        .current_dir(project)
        .stdin(Stdio::null())
        .env("CORVID_MODEL", "small")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", "ok")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", REPLIES)
        .env("CORVID_TEST_MOCK_LLM_CONFIDENCE", CONFIDENCE)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &log)
        .output()
        .unwrap();
    assert!(output.status.success(), "{command:?}: {}", said(&output));
    let mut sent: Vec<Sent> = std::fs::read_to_string(log)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: Value = serde_json::from_str(line).unwrap();
            let text = |field: &str| request[field].as_str().unwrap_or_default().to_string();
            // Only a request that carries a limit says one.
            assert!(!request.as_object().unwrap().contains_key("max_tokens") || request["max_tokens"].is_u64(), "{line}");
            let model = text("model");
            (text("prompt"), if model.is_empty() { "small".into() } else { model }, request["max_tokens"].as_u64())
        })
        .collect();
    sent.sort();
    sent
}

/// The model calls of each prompt a plan reaches, by the prompt's name.
fn calls_by_prompt(step: &PlanStep, found: &mut BTreeMap<String, PromptCalls>) {
    if let Some(calls) = &step.model_calls {
        found.insert(step.name.clone(), calls.clone());
    }
    for child in &step.children {
        calls_by_prompt(child, found);
    }
}

#[test]
fn both_engines_send_the_limit_the_budget_counts() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("main.cor"), PROGRAM).unwrap();
    std::fs::write(project.join("shared.cor"), SHARED).unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");

    let interpreted = requests_of(Command::new(corvid).args(["run", "--target", "interp", "main.cor"]), project, "interpreted.jsonl");
    let built = Command::new(corvid).args(["build", "--for-tests", "main.cor"]).current_dir(project).output().unwrap();
    assert!(built.status.success(), "build: {}", said(&built));
    let binary = project.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let native = requests_of(&mut Command::new(binary), project, "native.jsonl");

    let expected: Vec<Sent> = EXPECTED.iter().map(|(prompt, model, limit)| (prompt.to_string(), model.to_string(), *limit)).collect();
    assert_eq!(interpreted, expected, "the interpreter's requests");
    assert_eq!(native, expected, "the built program's requests");

    // What the bound counts for each of those requests.
    let path = project.join("main.cor");
    let (_, plan) = corvid_driver::compile_to_application_contract_and_plan(PROGRAM, path.to_str().unwrap(), "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let mut counted = BTreeMap::new();
    calls_by_prompt(&plan.costs["main"].tree, &mut counted);
    for (prompt, model, limit) in &expected {
        // An adversarial check's stages are prompts, which its bound names
        // and does not follow, so it is unknown whatever they carry.
        if matches!(prompt.as_str(), "propose_it" | "critique" | "settle") {
            assert!(!counted["checked"].unknown.is_empty(), "{:#?}", counted["checked"]);
            continue;
        }
        let calls = counted.get(prompt).unwrap_or_else(|| panic!("the plan reaches {prompt}: {counted:#?}"));
        match limit {
            Some(limit) => assert!(
                calls.calls.iter().any(|call| match &call.model {
                    CallModel::Named(named) => named == model && call.output_tokens_of(model) == *limit,
                    CallModel::DearestOf(models) => models.contains(model) && call.output_tokens_of(model) == *limit,
                    CallModel::DeploymentDefault => call.output_tokens == *limit,
                }),
                "{prompt} on {model} carries {limit}, which the bound must count: {calls:#?}"
            ),
            None => assert!(
                calls.unknown.iter().any(|reason| reason.kind == UnknownKind::NoMaxTokens),
                "{prompt} on {model} carries no limit, so its bound must be unknown: {calls:#?}"
            ),
        }
    }
}
