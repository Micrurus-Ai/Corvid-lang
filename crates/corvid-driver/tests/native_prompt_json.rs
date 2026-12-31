//! Native prompts exchange the public JSON form with the model through
//! the plan the compiler embeds (native scalar boundaries B1b): a record
//! with an `Option` and a sum type, a list, a `Decimal` and a `Duration`
//! reach the model as the interpreter shows them, and a structured reply
//! is read the way the interpreter reads it. Both tiers record the same
//! prompt text, arguments and reply, and return the same value.

use std::process::Command;
use std::sync::Arc;

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::{MockAdapter, Runtime};
use corvid_trace_schema::{read_events_from_path, TraceEvent};

const PROGRAM: &str = r#"
type Severity:
    | Low
    | High(reason: String)

type Ticket:
    title: String
    owner: Option<String>
    severity: Severity

type Verdict:
    summary: String
    assignee: Option<String>
    severity: Severity
    refund: Decimal

prompt triage(ticket: Ticket, tags: List<String>, budget: Decimal, wait: Duration) -> Verdict:
    """Triage {ticket} tagged {tags} within {budget} and {wait}"""

agent main() -> String:
    verdict = triage(Ticket("Login fails", None, High("outage")), ["auth", "sso"], 12.50, 90 seconds)
    return verdict.to_json()
"#;

const REPLY: &str = r#"{"summary":"auth outage","assignee":null,"severity":{"tag":"variant","type":"Severity","variant":"High","fields":["outage"]},"refund":"12.50","note":"ignored"}"#;

/// What a run recorded about its one prompt call.
#[derive(Debug, PartialEq)]
struct Recorded {
    rendered: Option<String>,
    args: Vec<serde_json::Value>,
    result: serde_json::Value,
}

fn recorded(trace: &std::path::Path) -> Recorded {
    let events = read_events_from_path(trace).unwrap();
    let (rendered, args) = events
        .iter()
        .find_map(|event| match event {
            TraceEvent::LlmCall { rendered, args, .. } => Some((rendered.clone(), args.clone())),
            _ => None,
        })
        .expect("the prompt call is recorded");
    let result = events
        .iter()
        .find_map(|event| match event {
            TraceEvent::LlmResult { result, .. } => Some(result.clone()),
            _ => None,
        })
        .expect("the reply is recorded");
    Recorded { rendered, args, result }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn structured_prompts_read_the_same_on_both_tiers() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");

    let traces = tempfile::tempdir().unwrap();
    let reply: serde_json::Value = serde_json::from_str(REPLY).unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("mock-1").reply("triage", reply)))
        .default_model("mock-1")
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(
        interpreted_record.rendered.as_deref(),
        Some(r#"Triage {"owner":null,"severity":{"fields":["outage"],"tag":"variant","type":"Severity","variant":"High"},"title":"Login fails"} tagged ["auth","sso"] within "12.50" and "PT1M30S""#)
    );

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, PROGRAM, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", format!(r#"{{"triage": {REPLY}}}"#))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let native = String::from_utf8_lossy(&output.stdout).trim_end().to_string();

    assert_eq!(native, interpreted.as_ref(), "both tiers read the reply into the same value");
    assert_eq!(
        interpreted.as_ref(),
        r#"{"assignee":null,"refund":"12.50","severity":{"fields":["outage"],"tag":"variant","type":"Severity","variant":"High"},"summary":"auth outage"}"#
    );
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers record the same call");
}

/// A reply that does not fit the declared type is refused on both tiers
/// with the field it lacks: the interpreter's unusable-reply error, and
/// native code's stop after its retries.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_missing_a_field_is_refused_on_both_tiers() {
    let program = "type Answer:\n    text: String\n    score: Int\n\nprompt grade(q: List<Int>) -> Answer:\n    \"\"\"Grade {q}\"\"\"\n\nagent main() -> String:\n    return grade([1, 2]).text\n";
    let reply = r#"{"text":"fine"}"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");

    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("mock-1").reply("grade", serde_json::from_str(reply).unwrap())))
        .default_model("mock-1")
        .build();
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the reply lacks `score`");
    assert!(error.to_string().contains("score"), "{error}");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", format!(r#"{{"grade": {reply}}}"#))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the native run must stop");
    assert!(stderr.contains("unusable reply") && stderr.contains("score"), "{stderr}");
}

/// A reply that does not decode is retried exactly as `with repair N`
/// says, on both tiers: the same number of calls, the same retry text
/// (the previous reply and why it failed), the same answer. A scalar
/// reply goes through the same request as any other, with its schema.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repairs_follow_with_repair_on_both_tiers() {
    let program = "prompt score(text: String) -> Int:\n    with repair 1\n    \"\"\"Score {text}\"\"\"\n\nagent main() -> Int:\n    return score(\"great\")\n";
    // The model first answers text that is not an Int, then 7.
    let replies = r#"{"score": ["very good", 7]}"#;
    std::env::set_var("CORVID_TEST_MOCK_LLM_REPLIES", replies);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");

    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(corvid_runtime::llm::mock::EnvVarMockAdapter::from_env()))
        .default_model("mock-1")
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the repair succeeds");
    assert_eq!(interpreted, corvid_driver::Value::Int(7));
    let interpreted_calls = all_rendered(runtime.tracer().path());
    assert_eq!(interpreted_calls.len(), 2, "one call and one repair");
    assert!(interpreted_calls[1].starts_with("Score \"great\"\n\nYour previous response was:\n\"very good\""), "{interpreted_calls:?}");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "7");
    assert_eq!(all_rendered(&native_trace), interpreted_calls, "both tiers make the same calls");

    // Without `with repair`, one call is all a prompt makes, on either tier.
    let no_repair = program.replace("    with repair 1\n", "");
    let ir = compile_to_ir_with_config_at_path(&no_repair, &source, None).expect("program compiles");
    std::fs::write(&source, &no_repair).unwrap();
    let binary = build_or_get_cached_native_for_tests(&source, &no_repair, &ir, None).expect("native build").path;
    let once_trace = traces.path().join("once.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &once_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies)
        .output()
        .unwrap();
    assert!(!output.status.success(), "an unusable reply with no repair stops the program");
    assert!(String::from_utf8_lossy(&output.stderr).contains("unusable reply"), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(all_rendered(&once_trace).len(), 1);
}

/// A reply that breaks a field's built-in rule is told so, in the repair's
/// retry and in the stop after it, in the one sentence a run, a built
/// program and the compiler say for a broken rule
/// (`corvid_ast::rule_refusal`), on both tiers. A rule with `else` words
/// is told those words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_that_breaks_a_rule_is_told_the_one_sentence_on_both_tiers() {
    let program = "type Person:\n    name: String where len_between(1, 20) else \"Give a name of up to 20 letters\"\n    age: Int where between(0, 150)\n\n\
                   prompt guess(text: String) -> Person:\n    with repair 1\n    \"\"\"Who is {text}\"\"\"\n\n\
                   agent main() -> String:\n    return guess(\"the oldest\").name\n";
    let cases = [
        (
            serde_json::json!({ "name": "Ana", "age": 969 }),
            "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)",
        ),
        (
            serde_json::json!({ "name": "", "age": 40 }),
            "`name`: Give a name of up to 20 letters (this value is \"\", which `len_between(1, 20)` refuses)",
        ),
    ];
    corvid_test_paths::linked_test_tools_staticlib();
    for (reply, sentence) in cases {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let source = src.join("main.cor");
        std::fs::write(&source, program).unwrap();
        let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");

        // The model gives the same broken answer every time it is asked.
        let traces = tempfile::tempdir().unwrap();
        let runtime = Runtime::builder()
            .llm(Arc::new(MockAdapter::new("mock-1").reply("guess", reply.clone())))
            .default_model("mock-1")
            .trace_to(traces.path())
            .build();
        let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the reply never keeps the rule").to_string();
        let interpreted_calls = all_rendered(runtime.tracer().path());
        assert_eq!(interpreted_calls.len(), 2, "one call and one repair: {interpreted_calls:#?}");
        assert!(interpreted_calls[1].contains(&format!("{sentence}\nRespond again")), "the retry: {}", interpreted_calls[1]);
        assert!(error.contains(sentence), "the interpreter's stop: {error}");

        let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
        let native_trace = traces.path().join("native.jsonl");
        let output = Command::new(&binary)
            .env("CORVID_TRACE_PATH", &native_trace)
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "guess": [reply.clone(), reply.clone()] }).to_string())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "the native run stops too");
        assert_eq!(all_rendered(&native_trace), interpreted_calls, "both tiers send the model the same retry");
        assert!(stderr.contains(sentence), "the built program's stop: {stderr}");
    }
}

fn all_rendered(trace: &std::path::Path) -> Vec<String> {
    read_events_from_path(trace)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::LlmCall { rendered, .. } => rendered,
            _ => None,
        })
        .collect()
}

/// A prompt's sampling reaches the model the same way on both tiers: its
/// own `with max_tokens` and the routed model's declared `temperature`,
/// resolved by the one rule both use (`IrPrompt::sampling`). Native code
/// once refused a sampling setting, and silently ignored a model's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sampling_reaches_the_model_on_both_tiers() {
    let program = "model fast:\n    temperature: 0.3\n\nprompt answer(question: String) -> String:\n    route:\n        _ -> fast\n    with max_tokens 50\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    return answer(\"why\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a sampling setting runs natively");
    let sampling = |trace: &std::path::Path| {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .find_map(|event| match event {
                TraceEvent::LlmCall { sampling, .. } => Some(sampling),
                _ => None,
            })
            .expect("the prompt call is recorded")
    };

    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("fast").reply("answer", serde_json::json!("because"))))
        .trace_to(traces.path())
        .build();
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let interpreted = sampling(runtime.tracer().path());
    assert_eq!(interpreted, Some(serde_json::json!({"temperature": 0.3, "max_tokens": 50})));

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": "because"}"#)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(sampling(&native_trace), interpreted, "native code sends the same sampling");

    // Both tiers record which route arm chose the model, and its estimate.
    let selected = |trace: &std::path::Path| {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .find_map(|event| match event {
                TraceEvent::ModelSelected { prompt, model, arm_index, cost_estimate, .. } => Some((prompt, model, arm_index, cost_estimate)),
                _ => None,
            })
    };
    let interpreted_selection = selected(runtime.tracer().path());
    assert_eq!(interpreted_selection.as_ref().map(|s| (s.0.as_str(), s.1.as_str(), s.2)), Some(("answer", "fast", Some(0))));
    assert_eq!(selected(&native_trace), interpreted_selection, "native code records the same selection");
}

/// Native prompt routes GR-1: a route with guards runs natively. One call's
/// record guard holds (arm 0), another falls to `_` (arm 2); both tiers
/// answer alike, record the same `ModelSelected` arm for each call, and
/// send each arm's model's own sampling.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_guarded_route_chooses_the_same_arm_on_both_tiers() {
    let program = "type Account:\n    tier: String\n\nmodel careful:\n    temperature: 0.1\n\nmodel quick:\n    temperature: 0.7\n\nprompt answer(question: String, account: Account) -> String:\n    route:\n        account.tier == \"enterprise\" -> careful\n        question.length() > 20 -> careful\n        _ -> quick\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    first = answer(\"why\", Account(\"enterprise\"))\n    second = answer(\"how\", Account(\"free\"))\n    return first + \"|\" + second\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a guarded route runs natively");
    let recorded = |trace: &std::path::Path| {
        let events = read_events_from_path(trace).unwrap();
        let selected: Vec<(String, Option<usize>)> = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::ModelSelected { model, arm_index, .. } => Some((model.clone(), *arm_index)),
                _ => None,
            })
            .collect();
        let sampling: Vec<Option<serde_json::Value>> = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { sampling, .. } => Some(sampling.clone()),
                _ => None,
            })
            .collect();
        (selected, sampling)
    };

    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("careful").reply("answer", serde_json::json!("because"))))
        .llm(Arc::new(MockAdapter::new("quick").reply("answer", serde_json::json!("because"))))
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(
        interpreted_record.0,
        vec![("careful".to_string(), Some(0)), ("quick".to_string(), Some(2))],
        "the interpreter's choices"
    );

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": ["because", "because"]}"#)
        // The collector runs at every allocation and the leak detector
        // counts: the guards read a `String` and a record (GR-1).
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert_eq!(count("ALLOCS="), count("RELEASES="), "every allocation is released: {stderr}");
    assert!(count("ALLOCS=").is_some(), "the leak detector reported: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers choose and sample alike");
}

/// A route whose guards all fail and which has no `_` arm fails the call on
/// both tiers, naming the prompt: `NoMatchingRoute`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_route_with_no_matching_arm_fails_on_both_tiers() {
    let program = "model careful:\n    temperature: 0.1\n\nprompt answer(question: String) -> String:\n    route:\n        question.length() > 400 -> careful\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    return answer(\"short\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("careful").reply("answer", serde_json::json!("because"))))
        .build();
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("no arm matches").to_string();
    assert!(error.contains("answer"), "{error}");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": "because"}"#)
        .output()
        .unwrap();
    assert!(!output.status.success(), "the native call fails too");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let expected = corvid_runtime::RuntimeError::NoMatchingRoute { prompt: "answer".into() }.to_string();
    assert!(stderr.contains(&expected) && error.contains(&expected), "native: {stderr}\ninterpreter: {error}");
}

const TOOL_GUARD_SRC: &str = "model careful:\n    temperature: 0.1\n\nmodel quick:\n    temperature: 0.7\n\ntool lookup_or_fail(name: String) -> Int\n\nprompt answer(question: String) -> String:\n    route:\n        lookup_or_fail(question) > 2 -> careful\n        _ -> quick\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    first = try answer(\"why\") else \"fallback\"\n    second = try answer(\"\") else \"fallback\"\n    return first + \"|\" + second\n";

/// Native prompt routes GR-2: a guard that calls a tool runs natively. When
/// the tool answers, both tiers take the same arm; when it fails (an empty
/// name), the failure unwinds out of the guard like any failing call, and
/// the `try` around the prompt takes its fallback on both tiers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_route_guard_that_calls_a_tool_runs_natively() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, TOOL_GUARD_SRC).unwrap();
    let ir = compile_to_ir_with_config_at_path(TOOL_GUARD_SRC, &source, None).expect("program compiles");
    let arms = |trace: &std::path::Path| -> Vec<(String, Option<usize>)> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::ModelSelected { model, arm_index, .. } => Some((model, arm_index)),
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .tool("lookup_or_fail", |args| async move {
            let name = args[0].as_str().unwrap_or_default().to_string();
            if name.is_empty() {
                Err(corvid_runtime::RuntimeError::ToolFailed { tool: "lookup_or_fail".into(), message: "the lookup service is down".into() })
            } else {
                Ok(serde_json::json!(name.chars().count()))
            }
        })
        .llm(Arc::new(MockAdapter::new("careful").reply("answer", serde_json::json!("because"))))
        .llm(Arc::new(MockAdapter::new("quick").reply("answer", serde_json::json!("because"))))
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("{interpreted:?}") };
    assert_eq!(interpreted.as_ref(), "because|fallback");
    let interpreted_arms = arms(runtime.tracer().path());
    assert_eq!(interpreted_arms, vec![("careful".to_string(), Some(0))]);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, TOOL_GUARD_SRC, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": "because"}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(arms(&native_trace), interpreted_arms, "and choose the same arm");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
}

/// Grounded methods GM-4c-2: native code writes the JSON form of a
/// grounded value, `{"value", "sources"}`, as the interpreter does, for a
/// grounded text and grounded numbers held in a record, a list and an
/// option. Its sources are read from the value's address. A sum is
/// recorded on both tiers as derived by `add`. Only the time each source
/// was read differs between two runs, and is set aside before comparing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grounded_value_has_the_same_json_form_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

prompt count_a(text: String) -> Grounded<Int> uses retrieval:
    """Count a in {text}"""

prompt count_b(text: String) -> Grounded<Int> uses retrieval:
    """Count b in {text}"""

prompt name_of(text: String) -> Grounded<String> uses retrieval:
    """Name {text}"""

type Report:
    title: Grounded<String>
    total: Grounded<Int>
    parts: List<Grounded<Int>>
    best: Option<Grounded<Int>>

agent main() -> String:
    first = count_a("x")
    second = count_b("x")
    parts = [first, second]
    report = Report(name_of("x"), first + second, parts, parts.first())
    return report.to_json()
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");

    let adapter = MockAdapter::new("mock-1")
        .reply("count_a", serde_json::json!(7))
        .reply("count_b", serde_json::json!(30))
        .reply("name_of", serde_json::json!("Q3"));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"count_a": 7, "count_b": 30, "name_of": "Q3"}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");

    // The form with each source's read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let form = |text: &str| {
        let mut value: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
        without_times(&mut value);
        value
    };
    let native = form(String::from_utf8_lossy(&output.stdout).trim_end());
    assert_eq!(native, form(interpreted.as_ref()), "both tiers write the same form");
    let source = |name: &str| serde_json::json!({ "kind": "retrieval", "name": name });
    assert_eq!(native["title"], serde_json::json!({ "value": "Q3", "sources": [source("name_of")] }));
    assert_eq!(native["total"]["value"], 37);
    assert_eq!(native["total"]["sources"], serde_json::json!([{ "kind": "derived", "name": "add" }]), "a sum is derived by its operator");
    assert_eq!(native["parts"], serde_json::json!([
        { "value": 7, "sources": [source("count_a")] },
        { "value": 30, "sources": [source("count_b")] },
    ]));
    assert_eq!(native["best"], serde_json::json!({ "value": 7, "sources": [source("count_a")] }));
}

/// A prompt argument that holds a grounded value inside a list or a record
/// is shown to the model as the value it holds, the same on both tiers.
/// Where a value came from stays with the runtime: the answer is still
/// grounded by its arguments.
///
/// Until 2026-12-11 the value inside was shown with its sources, each with
/// the millisecond it was read. The model was sent bookkeeping, and the
/// question was a different question on every run, so no recorded answer
/// could match (breadth test, finding 20). Both tiers now show a prompt's
/// arguments through `corvid_public_json::encode_shown_to_a_model`.
///
/// Native code once refused such an argument, because the one question it
/// asked was whether the type can be decoded, and a grounded value never
/// is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_prompt_is_shown_grounded_values_inside_its_arguments_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

prompt summarise(text: String) -> Grounded<String> uses retrieval:
    """Summarise {text}"""

prompt weigh(text: String) -> Grounded<Int> uses retrieval:
    """Weigh {text}"""

type Note:
    title: String
    body: Grounded<String>
    weight: Grounded<Int>

prompt answer(question: String, notes: List<Grounded<String>>, note: Note) -> String:
    """Answer {question} from {notes} and {note}"""

agent main() -> String:
    first = summarise("a")
    second = summarise("b")
    return answer("why", [first, second], Note("n", first, weigh("c")))
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");

    // What the `answer` call recorded as its arguments, with each source's
    // read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let shown = |trace: &std::path::Path| {
        let mut args = read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .find_map(|event| match event {
                TraceEvent::LlmCall { prompt, args, .. } if prompt == "answer" => Some(args),
                _ => None,
            })
            .expect("the answer call is recorded");
        args.iter_mut().for_each(without_times);
        args
    };

    let traces = tempfile::tempdir().unwrap();
    let adapter = MockAdapter::new("mock-1")
        .reply("summarise", serde_json::json!("S"))
        .reply("weigh", serde_json::json!(3))
        .reply("answer", serde_json::json!("because"));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    // The interpreter hands back the answer carrying its arguments'
    // sources, though the prompt is declared `-> String`.
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_args = shown(runtime.tracer().path());

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        // `summarise` is called twice: one reply for each call.
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"summarise": ["S", "S"], "weigh": 3, "answer": "because"}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());

    let native_args = shown(&native_trace);
    assert_eq!(native_args, interpreted_args, "both tiers show the model the same arguments");
    assert_eq!(native_args[1], serde_json::json!(["S", "S"]), "a list of grounded values is a list of values");
    assert_eq!(native_args[2], serde_json::json!({ "title": "n", "body": "S", "weight": 3 }), "a record's grounded fields are its fields");
    // Nothing of where a value came from is in what the model is shown.
    let shown_text = serde_json::Value::Array(native_args.clone()).to_string();
    for bookkeeping in ["sources", "retrieval", "summarise", "timestamp_ms"] {
        assert!(!shown_text.contains(bookkeeping), "the arguments carry `{bookkeeping}`: {shown_text}");
    }
}

/// A `cacheable: true` prompt answers a repeated call from the
/// prompt-response cache on both tiers: the model is asked once for the
/// same arguments, and the trace records the miss, the hit and the second
/// miss in the same order. Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cacheable_prompt_is_answered_from_the_cache_on_both_tiers() {
    let program = r#"
prompt classify(ticket: String) -> String:
    cacheable: true
    """Classify {ticket}."""

agent main() -> String:
    first = classify("refund please")
    second = classify("refund please")
    third = classify("where is my order")
    return first + "/" + second + "/" + third
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");

    // The model calls, answers and cache lookups a run recorded, in order.
    let steps = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { rendered, .. } => Some(format!("call {}", rendered.unwrap_or_default())),
                TraceEvent::LlmResult { .. } => Some("result".to_owned()),
                TraceEvent::PromptCache { hit, .. } => Some(format!("cache hit={hit}")),
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("mock-1").reply("classify", serde_json::json!("billing"))))
        .default_model("mock-1")
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    assert_eq!(interpreted.as_ref(), "billing/billing/billing");
    let interpreted_steps = steps(runtime.tracer().path());

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        // One answer for each call the model is asked: the repeated call
        // takes none, so the third call's answer is the second one here.
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"classify": ["billing", "shipping", "never asked"]}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "billing/billing/shipping");

    let native_steps = steps(&native_trace);
    assert_eq!(native_steps, interpreted_steps, "both tiers record the same calls and cache lookups");
    let lookups: Vec<&str> = native_steps.iter().filter(|step| step.starts_with("cache")).map(String::as_str).collect();
    assert_eq!(lookups, ["cache hit=false", "cache hit=true", "cache hit=false"]);
}

/// A `rollout` chooses between its variant and its baseline for each call
/// through the runtime, on both tiers: from one seed both make the same
/// choices in the same order, record each (`AbVariantChosen`) and the
/// selection that follows, and send the chosen model's own sampling.
/// Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rollout_makes_the_same_choices_on_both_tiers() {
    let program = "model steady:\n    temperature: 0.1\n\nmodel bold:\n    temperature: 0.9\n\nprompt answer(question: String) -> String:\n    rollout 50% bold, else steady\n    \"\"\"Answer {question}\"\"\"\n\nprompt always(question: String) -> String:\n    rollout 100% bold, else steady\n    \"\"\"Always {question}\"\"\"\n\nagent main() -> String:\n    a = answer(\"one\")\n    b = answer(\"two\")\n    c = answer(\"three\")\n    d = answer(\"four\")\n    e = answer(\"five\")\n    f = answer(\"six\")\n    return a + b + c + d + e + f + always(\"seven\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a rollout runs natively");

    // Each choice, each selection and each call's sampling, in order.
    let recorded = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::AbVariantChosen { prompt, variant, baseline, rollout_pct, chosen, .. } => {
                    Some(format!("chose {chosen} for {prompt} ({rollout_pct}% {variant}, else {baseline})"))
                }
                TraceEvent::ModelSelected { model, arm_index, .. } => Some(format!("selected {model} arm={arm_index:?}")),
                TraceEvent::LlmCall { model, sampling, .. } => Some(format!("call {model:?} {}", sampling.map(|s| s.to_string()).unwrap_or_default())),
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    let adapter = |name: &str| {
        Arc::new(MockAdapter::new(name).reply("answer", serde_json::json!(".")).reply("always", serde_json::json!("!")))
    };
    let runtime = Runtime::builder().llm(adapter("steady")).llm(adapter("bold")).rollout_seed(42).trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_record = recorded(runtime.tracer().path());
    let chosen = |record: &[String], model: &str| record.iter().filter(|line| line.starts_with(&format!("chose {model} for answer"))).count();
    assert_eq!(chosen(&interpreted_record, "bold") + chosen(&interpreted_record, "steady"), 6);
    assert!(chosen(&interpreted_record, "bold") > 0 && chosen(&interpreted_record, "steady") > 0, "the seed chooses both: {interpreted_record:#?}");
    assert!(interpreted_record.contains(&"chose bold for always (100% bold, else steady)".to_owned()), "{interpreted_record:#?}");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": [".", ".", ".", ".", ".", "."], "always": ["!"]}"#)
        .env("CORVID_ROLLOUT_SEED", "42")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers choose, select and sample alike");
}

/// A `with judged` guard runs natively as on the interpreter: the judge is
/// asked about every decoded answer, a score at or above the floor passes
/// it, and a score below is an unusable reply that `with repair` retries
/// with the judge's verdict as feedback. Both tiers make the same calls in
/// the same order. Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_judges_guard_asks_the_same_questions_on_both_tiers() {
    let program = |floor: &str| {
        format!(
            "type Summary:\n    title: String\n    words: Int\n\nprompt summarise(text: String) -> Summary:\n    with repair 1\n    with judged \"contains no names\" min {floor}\n    \"\"\"Summarise {{text}}\"\"\"\n\nagent main() -> String:\n    return summarise(\"the report\").to_json()\n"
        )
    };
    // Every model call a run recorded: the prompt asked, and what it was shown.
    let calls = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { prompt, rendered, .. } => Some(format!("{prompt}: {}", rendered.unwrap_or_default())),
                _ => None,
            })
            .collect()
    };
    corvid_test_paths::linked_test_tools_staticlib();

    // The judge scores 0.8: a floor of 0.5 passes it, a floor of 0.9 never.
    for (floor, passes) in [("0.5", true), ("0.9", false)] {
        let program = program(floor);
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let source = src.join("main.cor");
        std::fs::write(&source, &program).unwrap();
        let ir = compile_to_ir_with_config_at_path(&program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a judge's guard runs natively");

        let traces = tempfile::tempdir().unwrap();
        let answer = serde_json::json!({ "title": "Quarterly report", "words": 2, "note": "ignored" });
        let adapter = MockAdapter::new("mock-1")
            .reply("summarise", answer.clone())
            .reply("__corvid_eval_judge", serde_json::json!({ "score": 0.8 }));
        let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
        let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await;
        let interpreted_calls = calls(runtime.tracer().path());

        let binary = build_or_get_cached_native_for_tests(&source, &program, &ir, None).expect("native build").path;
        let native_trace = traces.path().join("native.jsonl");
        let replies = serde_json::json!({
            "summarise": [answer.clone(), answer.clone()],
            "__corvid_eval_judge": [{ "score": 0.8 }, { "score": 0.8 }],
        });
        let output = Command::new(&binary)
            .env("CORVID_TRACE_PATH", &native_trace)
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
            .env("CORVID_GC_TRIGGER", "1")
            .env("CORVID_DEBUG_ALLOC", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        let native_calls = calls(&native_trace);
        assert_eq!(native_calls, interpreted_calls, "floor {floor}: both tiers ask the same questions");

        if passes {
            let corvid_driver::Value::String(interpreted) = interpreted.expect("interpreter run") else { panic!("a String") };
            assert!(output.status.success(), "{stderr}");
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());
            // The judge is shown the decoded answer, without the key the
            // type does not declare.
            assert_eq!(native_calls.len(), 2, "{native_calls:#?}");
            assert!(native_calls[1].starts_with("__corvid_eval_judge: ") && native_calls[1].contains(r#"{"title":"Quarterly report","words":2}"#), "{native_calls:#?}");
            let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
            assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
        } else {
            let error = format!("{:?}", interpreted.expect_err("a score below the floor fails the call"));
            assert!(error.contains("judged guard failed"), "{error}");
            assert!(!output.status.success(), "the native call fails too");
            assert!(stderr.contains("judged guard failed") && stderr.contains("0.9") && stderr.contains("contains no names"), "{stderr}");
            // The answer, the judge, the repair's retry carrying the
            // verdict, and the judge again.
            assert_eq!(native_calls.len(), 4, "{native_calls:#?}");
            assert!(native_calls[2].contains("judged guard failed"), "the retry is told why: {native_calls:#?}");
            assert!(native_calls[2].contains("\n\nA judge refused it: ") && !native_calls[2].contains("schema validation"), "the retry says the judge refused it: {native_calls:#?}");
        }
    }
}

/// An adapter that writes down where each request asks the provider to
/// cache, and answers "Brief.".
struct CachePointsSeen(std::sync::Mutex<Vec<(String, Option<corvid_runtime::llm::CachePoint>)>>);

impl corvid_runtime::LlmAdapter for CachePointsSeen {
    fn name(&self) -> &str {
        "mock-1"
    }
    fn handles(&self, _model: &str) -> bool {
        true
    }
    fn call<'a>(
        &'a self,
        req: &'a corvid_runtime::llm::LlmRequestRef<'a>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<corvid_runtime::LlmResponse, corvid_runtime::RuntimeError>> + Send + 'a>> {
        self.0.lock().unwrap().push((req.rendered.to_owned(), req.cache_point));
        Box::pin(async { Ok(corvid_runtime::LlmResponse::new(serde_json::json!("Brief."), Default::default())) })
    }
}

/// `with provider_cache` asks the provider to cache the prompt's fixed
/// text, the template before its first placeholder, and a native binary
/// marks the same point the interpreter marks. A prompt without the
/// declaration marks nothing on either tier: caching is the author's
/// choice. Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_provider_cache_marks_the_same_point_on_both_tiers() {
    let program = "prompt brief(notes: String) -> String:\n    with provider_cache\n    \"Follow the house style. Summarize: {notes}\"\n\nprompt plain(notes: String) -> String:\n    \"Follow the house style. Summarize: {notes}\"\n\nagent main() -> String:\n    return brief(\"milk\") + plain(\"eggs\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a provider cache runs natively");

    let seen = Arc::new(CachePointsSeen(Default::default()));
    let runtime = Runtime::builder().llm(seen.clone()).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let fixed = "Follow the house style. Summarize: ".len();
    let interpreted_points: Vec<(String, Option<usize>)> = seen
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|(rendered, point)| {
            let bytes = match point {
                Some(corvid_runtime::llm::CachePoint::AfterPrefix { bytes }) => Some(*bytes),
                Some(other) => panic!("a template prompt marks its prefix, not {other:?}"),
                None => None,
            };
            (rendered.clone(), bytes)
        })
        .collect();
    assert_eq!(interpreted_points.iter().map(|(_, bytes)| *bytes).collect::<Vec<_>>(), [Some(fixed), None]);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let requests = dir.path().join("requests.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"brief": "Brief.", "plain": "Brief."}"#)
        // The stand-in model writes down each request it is sent.
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());

    let native_points: Vec<(String, Option<usize>)> = std::fs::read_to_string(&requests)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            let bytes = request["cache_point"]["after_prefix"].as_u64().map(|bytes| bytes as usize);
            assert!(bytes.is_some() || request["cache_point"].is_null(), "{request}");
            (request["rendered"].as_str().unwrap().to_owned(), bytes)
        })
        .collect();
    assert_eq!(native_points, interpreted_points, "both tiers send the same text and mark the same point");
}

/// A prompt with a `requires:` or an `output_format:` is answered by the
/// cheapest declared model that qualifies, selected by the runtime on both
/// tiers: each records the same `ModelSelected` and sends the selected
/// model's own sampling. A model a route names must produce the prompt's
/// output format too. Native code once refused these clauses by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_required_capability_selects_the_same_model_on_both_tiers() {
    let program = "model small:\n    provider: openai\n    name: \"small-1\"\n    capability: basic\n    output_format: markdown_strict\n    temperature: 0.7\n    input_cost_per_million: $1\n    output_cost_per_million: $2\n\nmodel large:\n    provider: openai\n    name: \"large-1\"\n    capability: expert\n    output_format: strict_json\n    temperature: 0.1\n    input_cost_per_million: $10\n    output_cost_per_million: $20\n\nprompt hard(question: String) -> String:\n    requires: expert\n    \"\"\"Answer {question}\"\"\"\n\nprompt easy(question: String) -> String:\n    requires: basic\n    \"\"\"Answer {question}\"\"\"\n\nprompt shaped(question: String) -> String:\n    output_format: strict_json\n    \"\"\"Answer {question}\"\"\"\n\nprompt routed(question: String) -> String:\n    output_format: strict_json\n    route:\n        _ -> large\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    return hard(\"a\") + easy(\"b\") + shaped(\"c\") + routed(\"d\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a required capability runs natively");

    // Each selection and each call's sampling, in order.
    let recorded = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::ModelSelected { prompt, model, capability_required, capability_picked, output_format_required, output_format_picked, arm_index, .. } => Some(format!(
                    "{prompt}: selected {model} (requires {capability_required:?}, has {capability_picked:?}; format {output_format_required:?}, has {output_format_picked:?}; arm {arm_index:?})"
                )),
                TraceEvent::LlmCall { prompt, model, sampling, .. } => Some(format!("{prompt}: call {model:?} {}", sampling.map(|s| s.to_string()).unwrap_or_default())),
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    // A declared model is a candidate only with a provider, and a model
    // with a provider is sent to it. The stand-in model a native test run
    // uses answers for every provider, so the interpreter uses it too; with
    // no replies set it answers every prompt with empty text.
    let runtime = Runtime::builder().llm(Arc::new(corvid_runtime::EnvVarMockAdapter::from_env())).trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_record = recorded(runtime.tracer().path());
    let selected = |record: &[String], prompt: &str| {
        record.iter().find(|line| line.starts_with(&format!("{prompt}: selected "))).cloned().unwrap_or_else(|| panic!("{prompt}: {record:#?}"))
    };
    assert!(selected(&interpreted_record, "hard").contains("selected large"), "{interpreted_record:#?}");
    assert!(selected(&interpreted_record, "easy").contains("selected small"), "the cheapest that qualifies: {interpreted_record:#?}");
    assert!(selected(&interpreted_record, "shaped").contains("selected large"), "{interpreted_record:#?}");
    assert!(selected(&interpreted_record, "routed").contains("selected large"), "{interpreted_record:#?}");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env_remove("CORVID_TEST_MOCK_LLM_REPLIES")
        .env_remove("CORVID_TEST_MOCK_LLM_RESPONSE")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers select and sample alike");
}

/// A `progressive:` prompt asks each stage's model in turn and keeps the
/// first answer confident enough for its stage, on both tiers: each
/// records the same selections, escalations and exhaustion, and sends each
/// stage's model's own sampling. Native code once refused the clause by
/// name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn progressive_stages_escalate_alike_on_both_tiers() {
    let program = "model cheap:\n    temperature: 0.1\n\nmodel mid:\n    temperature: 0.5\n\nmodel deep:\n    temperature: 0.9\n\nprompt answer(question: String) -> String:\n    progressive:\n        cheap below 0.9\n        mid below 0.5\n        deep\n    \"\"\"Answer {question}\"\"\"\n\nprompt unsure(question: String) -> String:\n    progressive:\n        cheap below 0.9\n        deep\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    return answer(\"a\") + unsure(\"b\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "progressive stages run natively");

    let recorded = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::ModelSelected { prompt, model, stage_index, .. } => Some(format!("{prompt}: selected {model} stage={stage_index:?}")),
                TraceEvent::LlmCall { prompt, model, sampling, .. } => Some(format!("{prompt}: call {model:?} {}", sampling.map(|s| s.to_string()).unwrap_or_default())),
                TraceEvent::ProgressiveEscalation { prompt, from_stage, to_stage, confidence_observed, threshold, .. } => {
                    Some(format!("{prompt}: escalated {from_stage}->{to_stage} at {confidence_observed} below {threshold}"))
                }
                TraceEvent::ProgressiveExhausted { prompt, stages, .. } => Some(format!("{prompt}: exhausted {stages:?}")),
                _ => None,
            })
            .collect()
    };

    // Every answer to `answer` reports 0.6 and every answer to `unsure` 0.2.
    let traces = tempfile::tempdir().unwrap();
    let adapter = |name: &str| {
        Arc::new(
            MockAdapter::new(name)
                .reply_with_confidence("answer", serde_json::json!("."), Default::default(), 0.6)
                .reply_with_confidence("unsure", serde_json::json!("."), Default::default(), 0.2),
        )
    };
    let runtime = Runtime::builder().llm(adapter("cheap")).llm(adapter("mid")).llm(adapter("deep")).trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let interpreted_record = recorded(runtime.tracer().path());
    // 0.6 falls short of the first stage and passes the second; 0.2 falls
    // short of the first and takes the last, which has no threshold.
    for expected in [
        "answer: escalated 0->1 at 0.6 below 0.9",
        "answer: selected mid stage=Some(1)",
        "unsure: escalated 0->1 at 0.2 below 0.9",
        "unsure: exhausted [\"cheap\", \"deep\"]",
    ] {
        assert!(interpreted_record.iter().any(|line| line == expected), "{expected}: {interpreted_record:#?}");
    }
    assert!(!interpreted_record.iter().any(|line| line.starts_with("answer: selected deep")), "{interpreted_record:#?}");
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": [".", "."], "unsure": [".", "."]}"#)
        .env("CORVID_TEST_MOCK_LLM_CONFIDENCE", r#"{"answer": 0.6, "unsure": 0.2}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers select, escalate and sample alike");
}

/// A progressive prompt's stages compare the answer's confidence capped by
/// its grounded arguments' own, on both tiers: an answer the model is sure
/// of (0.95) still escalates when the grounded value it was given is only
/// 0.5 sure. Native code refused a progressive prompt with a grounded
/// argument by name, since it did not read the argument's confidence
/// (native prompt clauses NC-7).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn progressive_stages_count_a_grounded_arguments_confidence_alike() {
    let program = "model cheap:\n    temperature: 0.1\n\nmodel deep:\n    temperature: 0.9\n\neffect retrieval:\n    data: grounded\n\nprompt find(question: String) -> Grounded<String> uses retrieval:\n    \"\"\"Find {question}\"\"\"\n\nprompt answer(found: Grounded<String>) -> String:\n    progressive:\n        cheap below 0.9\n        deep\n    \"\"\"Answer {found}\"\"\"\n\nagent main() -> String:\n    return answer(find(\"why\"))\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a progressive prompt with a grounded argument runs natively");

    let recorded = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::ProgressiveEscalation { prompt, from_stage, to_stage, confidence_observed, threshold, .. } => {
                    Some(format!("{prompt}: escalated {from_stage}->{to_stage} at {confidence_observed} below {threshold}"))
                }
                TraceEvent::ProgressiveExhausted { prompt, stages, .. } => Some(format!("{prompt}: exhausted {stages:?}")),
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    let adapter = |name: &str| {
        Arc::new(
            MockAdapter::new(name)
                .reply_with_confidence("find", serde_json::json!("the doc"), Default::default(), 0.5)
                .reply_with_confidence("answer", serde_json::json!("."), Default::default(), 0.95),
        )
    };
    let runtime = Runtime::builder().llm(adapter("cheap")).llm(adapter("deep")).default_model("cheap").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(
        interpreted_record,
        ["answer: escalated 0->1 at 0.5 below 0.9", "answer: exhausted [\"cheap\", \"deep\"]"],
        "the grounded argument's 0.5 caps the model's 0.95"
    );
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "cheap")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"find": ["the doc"], "answer": [".", "."]}"#)
        .env("CORVID_TEST_MOCK_LLM_CONFIDENCE", r#"{"find": 0.5, "answer": 0.95}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers escalate alike");
}

/// A call to an `adversarial:` prompt asks its proposer, its challenger
/// and its adjudicator in turn and records the verdict, on both tiers: the
/// same three model calls in the same order, each shown the earlier
/// answers, then the contradiction the adjudicator found and the
/// pipeline's completion. Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_adversarial_pipeline_runs_alike_on_both_tiers() {
    let program = "type Verdict:\n    contradiction: Bool\n    rationale: String\n\nprompt propose_answer(question: String) -> String:\n    \"\"\"Answer: {question}\"\"\"\n\nprompt critique(proposed: String) -> String:\n    \"\"\"Flaws in: {proposed}\"\"\"\n\nprompt weigh(proposed: String, flaws: String) -> Verdict:\n    \"\"\"Weigh {proposed} against {flaws}\"\"\"\n\nprompt verify(question: String) -> Verdict:\n    adversarial:\n        propose: propose_answer\n        challenge: critique\n        adjudicate: weigh\n    \"\"\"Verify\"\"\"\n\nagent main() -> String:\n    return verify(\"is it safe\").to_json()\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "an adversarial pipeline runs natively");

    let recorded = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { prompt, rendered, .. } => Some(format!("{prompt}: {}", rendered.unwrap_or_default())),
                TraceEvent::AdversarialContradiction { prompt, proposed, challenge, verdict, .. } => {
                    Some(format!("{prompt}: contradiction between {proposed:?} and {challenge:?}: {verdict}"))
                }
                TraceEvent::AdversarialPipelineCompleted { prompt, contradiction, .. } => Some(format!("{prompt}: completed, contradiction={contradiction}")),
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    let verdict = serde_json::json!({ "contradiction": true, "rationale": "the flaw stands" });
    let adapter = MockAdapter::new("mock-1")
        .reply("propose_answer", serde_json::json!("yes"))
        .reply("critique", serde_json::json!("untested"))
        .reply("weigh", verdict.clone());
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(interpreted_record.len(), 5, "three calls, the contradiction and the completion: {interpreted_record:#?}");
    assert!(interpreted_record[1].starts_with("critique: ") && interpreted_record[1].contains("yes"), "the challenger is shown the proposal: {interpreted_record:#?}");
    assert!(interpreted_record[2].contains("yes") && interpreted_record[2].contains("untested"), "the adjudicator is shown both: {interpreted_record:#?}");
    assert!(interpreted_record[3].starts_with("verify: contradiction between \"yes\" and \"untested\""), "{interpreted_record:#?}");
    assert_eq!(interpreted_record[4], "verify: completed, contradiction=true");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let replies = serde_json::json!({ "propose_answer": "yes", "critique": "untested", "weigh": verdict });
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers make the same calls and record the same verdict");
}

/// A stage of an `adversarial:` prompt is asked only with inputs that hold
/// its rules, on both tiers: a proposal longer than the challenger takes
/// stops the call before the challenger's model is asked. The interpreter
/// once asked it anyway, past the size its `@budget` was counted by.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_adversarial_stage_is_held_to_its_inputs_rules_on_both_tiers() {
    let program = "type Verdict:\n    contradiction: Bool\n    rationale: String\n\nprompt propose_answer(question: String) -> String:\n    \"\"\"Answer: {question}\"\"\"\n\nprompt critique(proposed: String where len_between(1, 5)) -> String:\n    \"\"\"Flaws in: {proposed}\"\"\"\n\nprompt weigh(proposed: String, flaws: String) -> Verdict:\n    \"\"\"Weigh {proposed} against {flaws}\"\"\"\n\nprompt verify(question: String) -> Verdict:\n    adversarial:\n        propose: propose_answer\n        challenge: critique\n        adjudicate: weigh\n    \"\"\"Verify\"\"\"\n\nagent main() -> String:\n    return verify(\"is it safe\").to_json()\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    let asked = |trace: &std::path::Path| -> Vec<String> {
        let calls = read_events_from_path(trace).unwrap().into_iter();
        calls.filter_map(|event| if let TraceEvent::LlmCall { prompt, .. } = event { Some(prompt) } else { None }).collect()
    };
    let refusal = "`critique`";

    let traces = tempfile::tempdir().unwrap();
    let verdict = serde_json::json!({ "contradiction": false, "rationale": "fine" });
    let adapter = MockAdapter::new("mock-1")
        .reply("propose_answer", serde_json::json!("yes, always"))
        .reply("critique", serde_json::json!("untested"))
        .reply("weigh", verdict.clone());
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let refused = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the proposal is longer than the challenger takes").to_string();
    assert!(refused.contains(refusal) && refused.contains("proposed"), "{refused}");
    assert_eq!(asked(runtime.tracer().path()), ["propose_answer"]);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let replies = serde_json::json!({ "propose_answer": "yes, always", "critique": "untested", "weigh": verdict });
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success() && stderr.contains(refusal) && stderr.contains("proposed"), "{stderr}");
    assert_eq!(asked(&native_trace), ["propose_answer"], "both tiers stop before the challenger is asked");
}

/// An `ensemble` asks its members at once and votes, on both tiers: each
/// records the same selections and the same vote (members, answers,
/// winner, agreement, weights), a `calibrated` prompt's recorded accuracy
/// weights the vote, and a disagreement goes to the configured model.
/// Native code once refused both clauses by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_ensemble_votes_alike_on_both_tiers() {
    let program = "model a:\n    temperature: 0.1\n\nmodel b:\n    temperature: 0.5\n\nmodel c:\n    temperature: 0.9\n\nmodel judge:\n    temperature: 0.2\n\nprompt answer(question: String) -> String:\n    ensemble [a, b, c] vote majority weighted_by accuracy_history\n    calibrated\n    \"\"\"Answer {question}\"\"\"\n\nprompt split(question: String) -> String:\n    ensemble [a, b] vote majority on disagreement escalate_to judge\n    \"\"\"Decide {question}\"\"\"\n\nagent main() -> String:\n    return answer(\"x\") + answer(\"y\") + split(\"z\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "an ensemble runs natively");

    // The selections and votes in order, then every model call sorted: the
    // members are asked at once, so their calls are recorded in any order.
    let recorded = |trace: &std::path::Path| -> (Vec<String>, Vec<String>) {
        let events = read_events_from_path(trace).unwrap();
        let ordered = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::ModelSelected { prompt, model, .. } => Some(format!("{prompt}: selected {model}")),
                TraceEvent::EnsembleVote { prompt, members, results, winner, agreement_rate, strategy, weights, escalated_to, .. } => Some(format!(
                    "{prompt}: {members:?} answered {results:?}; {winner} won at {agreement_rate} by {strategy}, weights {weights:?}, escalated to {escalated_to:?}"
                )),
                _ => None,
            })
            .collect();
        let mut calls: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { prompt, model, rendered, sampling, .. } => {
                    Some(format!("{prompt} {model:?} {} {}", rendered.clone().unwrap_or_default(), sampling.clone().map(|s| s.to_string()).unwrap_or_default()))
                }
                _ => None,
            })
            .collect();
        calls.sort();
        (ordered, calls)
    };

    let traces = tempfile::tempdir().unwrap();
    let text = |value: &str| serde_json::json!(value);
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("a").reply_with_calibration("answer", text("alpha"), Default::default(), true).reply("split", text("left"))))
        .llm(Arc::new(MockAdapter::new("b").reply_with_calibration("answer", text("beta"), Default::default(), false).reply("split", text("right"))))
        .llm(Arc::new(MockAdapter::new("c").reply_with_calibration("answer", text("beta"), Default::default(), false)))
        .llm(Arc::new(MockAdapter::new("judge").reply("split", text("final"))))
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    // Two of three say "beta", but only `a` has been right: its answer wins.
    assert_eq!(interpreted.as_ref(), "alphaalphafinal");
    let interpreted_record = recorded(runtime.tracer().path());
    assert!(
        interpreted_record.0.iter().any(|line| line.starts_with("answer: ") && line.contains("alpha won") && line.contains("weights Some([1.0, 0.0, 0.0])")),
        "{:#?}",
        interpreted_record.0
    );
    assert!(interpreted_record.0.iter().any(|line| line.starts_with("split: ") && line.contains("escalated to Some(\"judge\")")), "{:#?}", interpreted_record.0);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let replies = r#"{"answer@a": "alpha", "answer@b": "beta", "answer@c": "beta", "split@a": "left", "split@b": "right", "split@judge": "final"}"#;
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies)
        .env("CORVID_TEST_MOCK_LLM_CALIBRATION", r#"{"answer@a": true, "answer@b": false, "answer@c": false}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers select, ask and vote alike");
}

/// An adapter that writes down each request as the stand-in model's
/// request log writes it (the text, the role messages and the cache
/// point), and answers "Brief.".
struct RequestsSeen(std::sync::Mutex<Vec<serde_json::Value>>);

impl corvid_runtime::LlmAdapter for RequestsSeen {
    fn name(&self) -> &str {
        "mock-1"
    }
    fn handles(&self, _model: &str) -> bool {
        true
    }
    fn call<'a>(
        &'a self,
        req: &'a corvid_runtime::llm::LlmRequestRef<'a>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<corvid_runtime::LlmResponse, corvid_runtime::RuntimeError>> + Send + 'a>> {
        let cache_point = match req.cache_point {
            None => serde_json::Value::Null,
            Some(corvid_runtime::llm::CachePoint::AfterSystem) => serde_json::json!("after_system"),
            Some(corvid_runtime::llm::CachePoint::AfterPrefix { bytes }) => serde_json::json!({ "after_prefix": bytes }),
        };
        self.0.lock().unwrap().push(serde_json::json!({
            "rendered": req.rendered,
            "messages": req.messages.iter().map(|message| serde_json::json!({ "role": message.role, "content": message.content })).collect::<Vec<_>>(),
            "cache_point": cache_point,
        }));
        Box::pin(async { Ok(corvid_runtime::LlmResponse::new(serde_json::json!("Brief."), Default::default())) })
    }
}

/// A prompt written as `system:` and `user:` messages sends each as its
/// own role message from a native binary, as the interpreter does, and
/// `with provider_cache` on one marks the end of its system text. Native
/// code once refused role messages by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn role_messages_are_sent_alike_on_both_tiers() {
    let program = "prompt brief(notes: String, tone: String) -> String:\n    with provider_cache\n    system: \"Follow the house style. Be {tone}.\"\n    user: \"Summarize: {notes}\"\n\nprompt plain(notes: String) -> String:\n    system: \"Be exact.\"\n    user: \"Check: {notes}\"\n    assistant: \"Understood.\"\n\nagent main() -> String:\n    return brief(\"milk\", \"terse\") + plain(\"eggs\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "role messages run natively");

    let seen = Arc::new(RequestsSeen(Default::default()));
    let runtime = Runtime::builder().llm(seen.clone()).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_requests = seen.0.lock().unwrap().clone();
    assert_eq!(interpreted_requests.len(), 2);
    assert_eq!(
        interpreted_requests[0]["messages"],
        serde_json::json!([
            { "role": "system", "content": "Follow the house style. Be \"terse\"." },
            { "role": "user", "content": "Summarize: \"milk\"" },
        ])
    );
    assert_eq!(interpreted_requests[0]["cache_point"], "after_system");
    assert_eq!(interpreted_requests[1]["messages"].as_array().map(Vec::len), Some(3));
    assert!(interpreted_requests[1]["cache_point"].is_null());

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let requests = dir.path().join("requests.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"brief": "Brief.", "plain": "Brief."}"#)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());

    // What the binary sent, with the fields the interpreter's adapter kept.
    let native_requests: Vec<serde_json::Value> = std::fs::read_to_string(&requests)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            serde_json::json!({ "rendered": request["rendered"], "messages": request["messages"], "cache_point": request["cache_point"] })
        })
        .collect();
    assert_eq!(native_requests, interpreted_requests, "both tiers send the same text, messages and cache point");
}

/// A prompt with a history parameter sends the conversation from a native
/// binary as the interpreter does: the system message, the history in
/// order and the turn, recorded as one role-labeled text, with the oldest
/// history dropped to fit the answering model's declared context window.
/// Native code once refused a history parameter by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_conversation_with_history_is_sent_alike_on_both_tiers() {
    let program = "type AiMessage:\n    role: String\n    content: String\n\nmodel roomy:\n    context_window: 4000\n\nmodel tight:\n    context_window: 40\n\nprompt chat(history: List<AiMessage>, question: String) -> String:\n    route:\n        _ -> roomy\n    with max_tokens 10\n    system: \"Be terse.\"\n    user: \"{question}\"\n\nprompt squeezed(history: List<AiMessage>, question: String) -> String:\n    route:\n        _ -> tight\n    with max_tokens 10\n    system: \"Be terse.\"\n    user: \"{question}\"\n\nprompt plain(history: List<AiMessage>, question: String) -> String:\n    \"\"\"Answer {question}\"\"\"\n\nagent main() -> String:\n    past = [AiMessage(\"user\", \"What is the capital of France, the country in Europe?\"), AiMessage(\"assistant\", \"Paris is the capital of France.\"), AiMessage(\"user\", \"And of Spain?\")]\n    return chat(past, \"Italy?\") + squeezed(past, \"Italy?\") + plain(past, \"Italy?\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a history parameter runs natively");

    let seen = Arc::new(RequestsSeen(Default::default()));
    let runtime = Runtime::builder().llm(seen.clone()).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_requests = seen.0.lock().unwrap().clone();
    assert_eq!(interpreted_requests.len(), 3);
    let roles = |request: &serde_json::Value| -> Vec<String> {
        request["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap().to_owned()).collect()
    };
    // The roomy model is sent everything; the tight one loses the oldest
    // history message; a prompt with no role messages sends its text as
    // the turn after the history.
    assert_eq!(roles(&interpreted_requests[0]), ["system", "user", "assistant", "user", "user"]);
    assert_eq!(roles(&interpreted_requests[1]), ["system", "assistant", "user", "user"]);
    assert_eq!(roles(&interpreted_requests[2]), ["user", "assistant", "user", "user"]);
    assert!(interpreted_requests[0]["rendered"].as_str().unwrap().starts_with("[system] Be terse.\n[user] What is the capital"), "{}", interpreted_requests[0]["rendered"]);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let requests = dir.path().join("requests.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"chat": "Brief.", "squeezed": "Brief.", "plain": "Brief."}"#)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());

    let native_requests: Vec<serde_json::Value> = std::fs::read_to_string(&requests)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            serde_json::json!({ "rendered": request["rendered"], "messages": request["messages"], "cache_point": request["cache_point"] })
        })
        .collect();
    assert_eq!(native_requests, interpreted_requests, "both tiers send the same conversation");
}

/// An `ensemble` whose answer is a record votes on each answer's public
/// JSON on both tiers, so two members that give the same record agree
/// however the model ordered its keys, and both tiers record the same
/// texts. Native code once refused an ensemble with such an answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_ensemble_votes_on_a_record_alike_on_both_tiers() {
    let program = "type Verdict:\n    ok: Bool\n    reason: String\n\nmodel a:\n    temperature: 0.1\n\nmodel b:\n    temperature: 0.5\n\nmodel c:\n    temperature: 0.9\n\nprompt review(change: String) -> Verdict:\n    ensemble [a, b, c] vote majority\n    \"\"\"Review {change}\"\"\"\n\nagent main() -> String:\n    return review(\"the patch\").reason\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "an ensemble with a record answer runs natively");

    let votes = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::EnsembleVote { members, results, winner, agreement_rate, .. } => Some(format!("{members:?} answered {results:?}; {winner} won at {agreement_rate}")),
                _ => None,
            })
            .collect()
    };

    // `a` and `c` give the same record with their keys in different orders
    // and one extra key; `b` disagrees.
    let yes = serde_json::json!({ "ok": true, "reason": "tested" });
    let yes_reordered = serde_json::json!({ "reason": "tested", "note": "ignored", "ok": true });
    let no = serde_json::json!({ "ok": false, "reason": "untested" });
    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("a").reply("review", yes.clone())))
        .llm(Arc::new(MockAdapter::new("b").reply("review", no.clone())))
        .llm(Arc::new(MockAdapter::new("c").reply("review", yes_reordered.clone())))
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    assert_eq!(interpreted.as_ref(), "tested");
    let interpreted_votes = votes(runtime.tracer().path());
    assert_eq!(interpreted_votes.len(), 1);
    assert!(interpreted_votes[0].contains(r#"{"ok":true,"reason":"tested"} won at 0.66"#), "{interpreted_votes:#?}");

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let native_trace = traces.path().join("native.jsonl");
    let replies = serde_json::json!({ "review@a": yes, "review@b": no, "review@c": yes_reordered });
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer alike");
    assert_eq!(votes(&native_trace), interpreted_votes, "both tiers vote on and record the same texts");
}

/// A prompt that names no model is answered by the default model, and a
/// context window that model declares applies to it on both tiers: the
/// oldest history is dropped to fit. The window was once looked up by the
/// call's own model name, which is empty then, so no window applied.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_default_models_context_window_applies_on_both_tiers() {
    let program = "type AiMessage:\n    role: String\n    content: String\n\nmodel tight:\n    context_window: 40\n\nprompt chat(history: List<AiMessage>, question: String) -> String:\n    with max_tokens 10\n    system: \"Be terse.\"\n    user: \"{question}\"\n\nagent main() -> String:\n    past = [AiMessage(\"user\", \"What is the capital of France, the country in Europe?\"), AiMessage(\"assistant\", \"Paris is the capital of France.\"), AiMessage(\"user\", \"And of Spain?\")]\n    return chat(past, \"Italy?\")\n";
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()));

    let seen = Arc::new(RequestsSeen(Default::default()));
    let runtime = Runtime::builder().llm(seen.clone()).default_model("tight").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };
    let interpreted_requests = seen.0.lock().unwrap().clone();
    let roles = |request: &serde_json::Value| -> Vec<String> {
        request["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap().to_owned()).collect()
    };
    // The oldest history message does not fit the default model's window.
    assert_eq!(roles(&interpreted_requests[0]), ["system", "assistant", "user", "user"]);

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let requests = dir.path().join("requests.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "tight")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"chat": "Brief."}"#)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());
    let native_requests: Vec<serde_json::Value> = std::fs::read_to_string(&requests)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            serde_json::json!({ "rendered": request["rendered"], "messages": request["messages"], "cache_point": request["cache_point"] })
        })
        .collect();
    assert_eq!(native_requests, interpreted_requests, "both tiers send the same fitted conversation");
}

/// A grounded number used as an index chooses what is read, so the item
/// carries its sources, after the list's when the list is grounded too,
/// in a built binary as on the interpreter: an item a grounded index chose
/// out of a plain list is grounded by the index alone. Native code once
/// refused a grounded index by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grounded_index_grounds_what_it_reads_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

prompt find_rank(topic: String) -> Grounded<Int> uses retrieval:
    """Rank of {topic}"""

prompt find_tags(topic: String) -> Grounded<List<String>> uses retrieval:
    """Tags for {topic}"""

prompt find_sizes(topic: String) -> Grounded<List<Int>> uses retrieval:
    """Sizes for {topic}"""

type Picks:
    chosen: Grounded<String>
    picked: Grounded<String>
    size: Grounded<Int>

agent main() -> String:
    rank = find_rank("birds")
    tags = find_tags("birds")
    sizes = find_sizes("birds")
    plain = ["a", "bcd", "ef"]
    picks = Picks(tags[rank], plain[rank], sizes[rank])
    return picks.to_json()
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a grounded index runs natively");

    let adapter = MockAdapter::new("mock-1")
        .reply("find_rank", serde_json::json!(1))
        .reply("find_tags", serde_json::json!(["tit", "wren"]))
        .reply("find_sizes", serde_json::json!([10, 20]));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"find_rank": 1, "find_tags": [["tit", "wren"]], "find_sizes": [[10, 20]]}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");

    // The form with each source's read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let form = |text: &str| {
        let mut value: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
        without_times(&mut value);
        value
    };
    let native = form(String::from_utf8_lossy(&output.stdout).trim_end());
    assert_eq!(native, form(interpreted.as_ref()), "both tiers write the same form");
    let source = |name: &str| serde_json::json!({ "kind": "retrieval", "name": name });
    assert_eq!(native["chosen"], serde_json::json!({ "value": "wren", "sources": [source("find_tags"), source("find_rank")] }), "the list's sources, then the index's");
    assert_eq!(native["picked"], serde_json::json!({ "value": "bcd", "sources": [source("find_rank")] }), "a plain list's item is grounded by the index");
    assert_eq!(native["size"], serde_json::json!({ "value": 20, "sources": [source("find_sizes"), source("find_rank")] }));
}

/// A `match` arm can work on a grounded value it has not named, in a
/// built binary as on the interpreter: an operator on a grounded field
/// and a method chain on one, each carrying the value's sources. Native
/// code once refused such an arm and asked the author to bind the value
/// to a name first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_match_arm_works_on_an_unnamed_grounded_value_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

prompt count_a(text: String) -> Grounded<Int> uses retrieval:
    """Count a in {text}"""

prompt name_of(text: String) -> Grounded<String> uses retrieval:
    """Name {text}"""

type Row:
    size: Grounded<Int>
    label: Grounded<String>

type Out:
    total: Grounded<Int>
    width: Grounded<Int>

agent pick(kind: Int) -> String:
    row = Row(count_a("x"), name_of("x"))
    total = match kind:
        0 -> row.size + 1
        _ -> row.size * 2
    width = match kind:
        0 -> row.label.length()
        _ -> row.label.trim().length()
    return Out(total, width).to_json()

agent main() -> String:
    return pick(0) + "|" + pick(1)
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "an arm on an unnamed grounded value runs natively");

    let adapter = MockAdapter::new("mock-1").reply("count_a", serde_json::json!(7)).reply("name_of", serde_json::json!(" Q3 "));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"count_a": [7, 7], "name_of": [" Q3 ", " Q3 "]}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");

    // The form with each source's read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let forms = |text: &str| -> Vec<serde_json::Value> {
        text.split('|')
            .map(|part| {
                let mut value: serde_json::Value = serde_json::from_str(part).unwrap_or_else(|e| panic!("{e}: {part}"));
                without_times(&mut value);
                value
            })
            .collect()
    };
    let native = forms(String::from_utf8_lossy(&output.stdout).trim_end());
    assert_eq!(native, forms(interpreted.as_ref()), "both tiers write the same forms");
    assert_eq!((native[0]["total"]["value"].clone(), native[0]["width"]["value"].clone()), (serde_json::json!(8), serde_json::json!(4)));
    assert_eq!((native[1]["total"]["value"].clone(), native[1]["width"]["value"].clone()), (serde_json::json!(14), serde_json::json!(2)));
    assert!(!native[0]["total"]["sources"].as_array().unwrap().is_empty() && !native[1]["width"]["sources"].as_array().unwrap().is_empty(), "the arms' results keep their sources: {native:?}");
}

/// A grounded number assigned into a slot that already holds one, a
/// record's field or a list's item, replaces it with its sources, in a
/// built binary as on the interpreter, and the value the slot held is let
/// go. Native code once refused the assignment by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grounded_number_is_assigned_into_a_slot_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

prompt count_a(text: String) -> Grounded<Int> uses retrieval:
    """Count a in {text}"""

prompt count_b(text: String) -> Grounded<Int> uses retrieval:
    """Count b in {text}"""

type Tally:
    seen: Grounded<Int>

type Out:
    seen: Grounded<Int>
    first: Grounded<Int>
    second: Grounded<Int>

agent main() -> String:
    a = count_a("x")
    b = count_b("x")
    tally = Tally(a)
    tally.seen = b
    counts = [a, a]
    counts[0] = b
    return Out(tally.seen, counts[0], counts[1]).to_json()
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "assigning a grounded number into a slot runs natively");

    let adapter = MockAdapter::new("mock-1").reply("count_a", serde_json::json!(7)).reply("count_b", serde_json::json!(30));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"count_a": 7, "count_b": 30}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");

    // The form with each source's read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let form = |text: &str| {
        let mut value: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
        without_times(&mut value);
        value
    };
    let native = form(String::from_utf8_lossy(&output.stdout).trim_end());
    assert_eq!(native, form(interpreted.as_ref()), "both tiers write the same form");
    let source = |name: &str| serde_json::json!({ "kind": "retrieval", "name": name });
    assert_eq!(native["seen"], serde_json::json!({ "value": 30, "sources": [source("count_b")] }), "the field holds the new value and its sources");
    assert_eq!(native["first"], serde_json::json!({ "value": 30, "sources": [source("count_b")] }), "the item holds the new value and its sources");
    assert_eq!(native["second"], serde_json::json!({ "value": 7, "sources": [source("count_a")] }), "the other item is untouched");
}

/// A grounded `Option` keeps its sources in a built binary whether it is
/// `Some` or `None`, as on the interpreter (native grounded option GO-1).
/// Natively a plain `None` is a null pointer with no address to key
/// sources by, so an optional field read from a grounded record lost the
/// record's sources when it was `None`. A grounded `Option` is now a heap
/// value holding the option: made by a field read or an item read,
/// passed through an agent, written as JSON,
/// matched on, and read where its sources are dropped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grounded_option_keeps_its_sources_found_or_not_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

type Row:
    label: String
    size: Option<Int>
    note: Option<String>
    nick: Option<String>

prompt find_row(topic: String) -> Grounded<Row> uses retrieval:
    """Row for {topic}"""

prompt find_nicks(topic: String) -> Grounded<List<Option<String>>> uses retrieval:
    """Nicknames for {topic}"""

agent pass_on(found: Grounded<Option<String>>) -> Grounded<Option<String>>:
    return found

agent number_form(n: Grounded<Int>) -> String:
    return n.to_json()

agent text_form(text: Grounded<String>) -> String:
    return text.to_json()

agent main() -> String:
    row = find_row("owl")
    note = row.note
    size = row.size
    nick = pass_on(row.nick)
    nicks = find_nicks("birds")
    first = nicks[0]
    missing = nicks[1]
    plain_size = match size.unwrap_discarding_sources():
        Some(n) -> n
        None -> -1
    plain_note = match pass_on(note).unwrap_discarding_sources():
        Some(text) -> text
        None -> "no note"
    size_seen = match size:
        Some(n) -> number_form(n)
        None -> "0"
    nick_seen = match nick:
        Some(text) -> text_form(text)
        None -> "0"
    note_seen = match note:
        Some(text) -> text_form(text)
        None -> "0"
    missing_seen = match missing:
        Some(_) -> "1"
        None -> "0"
    large = plain_size > 100
    guarded = match size:
        Some(n) if large -> number_form(n)
        Some(_) -> "2"
        None -> "0"
    return "[" + note.to_json() + "," + size.to_json() + "," + nick.to_json() + "," + first.to_json() + "," + missing.to_json() + "," + plain_size.to_json() + "," + plain_note.to_json() + "," + size_seen + "," + nick_seen + "," + note_seen + "," + missing_seen + "," + guarded + "]"
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a grounded `Option` runs natively");

    let row = serde_json::json!({ "label": "owl", "size": 4, "note": null, "nick": "hooter" });
    let adapter = MockAdapter::new("mock-1")
        .reply("find_row", row.clone())
        .reply("find_nicks", serde_json::json!(["tit", null]));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let replies = serde_json::json!({ "find_row": row, "find_nicks": [["tit", null]] });
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");

    // The form with each source's read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let form = |text: &str| {
        let mut value: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
        without_times(&mut value);
        value
    };
    let native = form(String::from_utf8_lossy(&output.stdout).trim_end());
    assert_eq!(native, form(interpreted.as_ref()), "both tiers write the same form");
    let from = |name: &str| serde_json::json!([{ "kind": "retrieval", "name": name }]);
    assert_eq!(native[0], serde_json::json!({ "value": null, "sources": from("find_row") }), "a missing field keeps the record's sources");
    assert_eq!(native[1], serde_json::json!({ "value": 4, "sources": from("find_row") }), "a number that was found");
    assert_eq!(native[2], serde_json::json!({ "value": "hooter", "sources": from("find_row") }), "through an agent and back");
    assert_eq!(native[3], serde_json::json!({ "value": "tit", "sources": from("find_nicks") }), "an item of a grounded list");
    assert_eq!(native[4], serde_json::json!({ "value": null, "sources": from("find_nicks") }), "an empty item keeps the list's sources");
    assert_eq!(native[5], serde_json::json!(4), "the option read where its sources are dropped");
    assert_eq!(native[6], serde_json::json!("no note"));
    // A `match` on one, without dropping its sources: the payload `Some`
    // binds is grounded by the option's sources (GO-1b).
    assert_eq!(native[7], serde_json::json!({ "value": 4, "sources": from("find_row") }), "a number bound by `Some` is a grounded number");
    assert_eq!(native[8], serde_json::json!({ "value": "hooter", "sources": from("find_row") }), "a text bound by `Some` keeps the sources");
    assert_eq!(native[9], serde_json::json!(0), "`None` is matched on a missing field");
    assert_eq!(native[10], serde_json::json!(0), "and on an empty item");
    assert_eq!(native[11], serde_json::json!(2), "a guard that fails lets go of the number its pattern made (the leak count above)");
}

/// A use of a grounded `Option` native code does not hold yet is refused
/// by name, never compiled as a plain option (native grounded option
/// GO-1): the tier picker sends the program to the interpreter, which
/// keeps the sources.
#[test]
fn a_method_on_a_grounded_option_is_refused_natively_by_name() {
    let program = r#"
effect retrieval:
    data: grounded

type Row:
    label: String
    note: Option<String>

prompt find_row(topic: String) -> Grounded<Row> uses retrieval:
    """Row for {topic}"""

agent main() -> String:
    row = find_row("owl")
    return row.note.unwrap_or("none").unwrap_discarding_sources()
"#;
    let ir = corvid_driver::compile_to_ir(program).expect("program compiles");
    let reason = corvid_driver::native_ability(&ir).expect_err("refused natively").to_string();
    assert!(reason.contains("grounded `Option`"), "{reason}");
}

/// A prompt that answers `Grounded<Option<T>>` is grounded in a built
/// binary whether it answers a value or nothing, as on the interpreter
/// (native grounded option GO-2). Native code once refused such a prompt:
/// an answer of `None` had no address to keep the prompt as its source.
/// A read out of a grounded map answers one too (GO-3), which native code
/// also refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_prompt_answers_a_grounded_option_on_both_tiers() {
    let program = r#"
effect retrieval:
    data: grounded

prompt find_size(topic: String) -> Grounded<Option<Int>> uses retrieval:
    """Size of {topic}"""

prompt find_gap(topic: String) -> Grounded<Option<Int>> uses retrieval:
    """Gap of {topic}"""

prompt find_note(topic: String) -> Grounded<Option<String>> uses retrieval:
    """Note on {topic}"""

prompt find_blank(topic: String) -> Grounded<Option<String>> uses retrieval:
    """Blank on {topic}"""

prompt find_counts(topic: String) -> Grounded<Map<String, Int>> uses retrieval:
    """Counts for {topic}"""

prompt find_key(topic: String) -> Grounded<String> uses retrieval:
    """Key for {topic}"""

agent text_form(text: Grounded<String>) -> String:
    return text.to_json()

agent main() -> String:
    size = find_size("owl")
    gap = find_gap("owl")
    note = find_note("owl")
    blank = find_blank("owl")
    seen = match note:
        Some(text) -> text_form(text)
        None -> "0"
    unseen = match blank:
        Some(text) -> text_form(text)
        None -> "0"
    counts = find_counts("birds")
    key = find_key("birds")
    hit = counts["owl"]
    miss = counts["emu"]
    by_key = counts[key]
    return "[" + size.to_json() + "," + gap.to_json() + "," + note.to_json() + "," + blank.to_json() + "," + seen + "," + unseen + "," + hit.to_json() + "," + miss.to_json() + "," + by_key.to_json() + "]"
"#;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a prompt that answers a grounded `Option` runs natively");

    let adapter = MockAdapter::new("mock-1")
        .reply("find_size", serde_json::json!(4))
        .reply("find_gap", serde_json::Value::Null)
        .reply("find_note", serde_json::json!("hoots"))
        .reply("find_blank", serde_json::Value::Null)
        .reply("find_counts", serde_json::json!({ "owl": 4, "tit": 9 }))
        .reply("find_key", serde_json::json!("tit"));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got {interpreted:?}") };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native_for_tests(&source, program, &ir, None).expect("native build").path;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"find_size": 4, "find_gap": null, "find_note": "hoots", "find_blank": null, "find_counts": {"owl": 4, "tit": 9}, "find_key": "tit"}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");

    // The form with each source's read time set aside.
    fn without_times(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("timestamp_ms");
                fields.values_mut().for_each(without_times);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(without_times),
            _ => {}
        }
    }
    let form = |text: &str| {
        let mut value: serde_json::Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
        without_times(&mut value);
        value
    };
    let native = form(String::from_utf8_lossy(&output.stdout).trim_end());
    assert_eq!(native, form(interpreted.as_ref()), "both tiers write the same form");
    let from = |name: &str| serde_json::json!([{ "kind": "retrieval", "name": name }]);
    assert_eq!(native[0], serde_json::json!({ "value": 4, "sources": from("find_size") }));
    assert_eq!(native[1], serde_json::json!({ "value": null, "sources": from("find_gap") }), "an answer of nothing keeps the prompt as its source");
    assert_eq!(native[2], serde_json::json!({ "value": "hoots", "sources": from("find_note") }));
    assert_eq!(native[3], serde_json::json!({ "value": null, "sources": from("find_blank") }));
    assert_eq!(native[4], serde_json::json!({ "value": "hoots", "sources": from("find_note") }), "the text `Some` binds keeps the prompt as its source");
    assert_eq!(native[5], serde_json::json!(0));
    // A read out of a grounded map (GO-3): found or not, it carries the
    // map's sources, and a grounded key adds its own after them.
    let both = serde_json::json!([{ "kind": "retrieval", "name": "find_counts" }, { "kind": "retrieval", "name": "find_key" }]);
    assert_eq!(native[6], serde_json::json!({ "value": 4, "sources": from("find_counts") }), "a key that is there");
    assert_eq!(native[7], serde_json::json!({ "value": null, "sources": from("find_counts") }), "a missing key keeps the map's sources");
    assert_eq!(native[8], serde_json::json!({ "value": 9, "sources": both }), "the map's sources, then the key's");
}
