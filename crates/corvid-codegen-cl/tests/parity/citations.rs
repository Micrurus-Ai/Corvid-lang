//! A prompt that `cites ... strictly` refuses an answer that quotes
//! nothing from its grounded input. That refusal is an outage of kind
//! `Model` on both engines: a `try ... else` takes it, and without one
//! the run stops saying why. Each program runs on the interpreter and as
//! a compiled binary, which must release every allocation, the uncited
//! answer included.

use super::{assert_no_leaks, entry_name, ir_of, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;
use corvid_runtime::{MockAdapter, ProgrammaticApprover, Runtime};
use std::sync::Arc;

const PROGRAM: &str = r#"
effect retrieval:
    data: grounded

tool grounded_echo(s: String) -> Grounded<String> uses retrieval

prompt answer(ctx: Grounded<String>) -> Grounded<String>:
    cites ctx strictly
    "Answer from {ctx}"
"#;

const WITH_A_FALLBACK: &str = r#"
agent main() -> String:
    ctx = grounded_echo("alpha beta gamma delta epsilon")
    reply = try answer(ctx) else grounded_echo("the notes do not answer that")
    return "answer: " + reply
"#;

const WITHOUT_ONE: &str = r#"
agent main() -> String:
    ctx = grounded_echo("alpha beta gamma delta epsilon")
    return "answer: " + answer(ctx)
"#;

/// The proposal's own program: the fallback is a reason, and an arm says
/// something around the cited answer.
const MATCHED: &str = r#"
agent asked(ctx: Grounded<String>) -> Result<Grounded<String>, String>:
    return try Ok(answer(ctx)) else Err("the notes do not answer that")

agent main() -> String:
    ctx = grounded_echo("alpha beta gamma delta epsilon")
    return match asked(ctx):
        Ok(reply) -> "answer: " + reply
        Err(why) -> why
"#;

const QUOTES_NOTHING: &str = "unrelated answer";
const QUOTES_THE_CONTEXT: &str = "beta gamma delta epsilon";

/// What each engine ends with: the printed answer, or the failure's words.
struct Ended {
    interpreted: Result<String, String>,
    compiled: Result<String, String>,
}

fn run_both(main: &str, reply: &str) -> Ended {
    let src = format!("{PROGRAM}{main}");
    let ir = ir_of(&src);
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("grounded_echo", |args| async move { Ok(args[0].clone()) })
        .llm(Arc::new(MockAdapter::new("mock-1").reply("answer", serde_json::json!(reply))))
        .default_model("mock-1")
        .build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .map(|value| {
            let agent = ir.agents.iter().find(|agent| agent.name == entry_name(&ir)).expect("entry agent");
            corvid_vm::printed_result(&ir, agent, &value)
        })
        .map_err(|error| error.to_string());

    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = crate::native_command(&produced)
        .env("CORVID_DEBUG_ALLOC", "1")
        .env("CORVID_APPROVE_AUTO", "1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_RESPONSE", reply)
        .env("CORVID_MODEL", "mock-1")
        .output()
        .expect("run compiled binary");
    let stdout = String::from_utf8_lossy(&output.stdout).trim_end_matches(['\r', '\n']).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let compiled = if output.status.success() {
        assert_no_leaks(&stderr, &src);
        Ok(stdout)
    } else {
        Err(stderr)
    };
    Ended { interpreted, compiled }
}

#[test]
fn a_fallback_takes_an_answer_that_quotes_nothing_on_both_engines() {
    let ended = run_both(WITH_A_FALLBACK, QUOTES_NOTHING);
    assert_eq!(ended.interpreted.as_deref(), Ok("answer: the notes do not answer that"));
    assert_eq!(ended.compiled.as_deref(), Ok("answer: the notes do not answer that"));
}

#[test]
fn an_answer_that_quotes_its_context_is_returned_on_both_engines() {
    let ended = run_both(WITH_A_FALLBACK, QUOTES_THE_CONTEXT);
    assert_eq!(ended.interpreted.as_deref(), Ok("answer: beta gamma delta epsilon"));
    assert_eq!(ended.compiled.as_deref(), Ok("answer: beta gamma delta epsilon"));
}

#[test]
fn without_a_try_both_engines_stop_and_say_why() {
    let ended = run_both(WITHOUT_ONE, QUOTES_NOTHING);
    let said = "citation verification failed for prompt `answer`";
    let interpreted = ended.interpreted.expect_err("the interpreter stops");
    assert!(interpreted.contains(said), "{interpreted}");
    let compiled = ended.compiled.expect_err("the binary stops");
    assert!(compiled.contains(said), "{compiled}");
    assert!(!compiled.contains("panicked"), "a stop, not a crash: {compiled}");
}

#[test]
fn a_match_on_the_result_says_the_reason_or_the_cited_answer_on_both_engines() {
    let ended = run_both(MATCHED, QUOTES_NOTHING);
    assert_eq!(ended.interpreted.as_deref(), Ok("the notes do not answer that"));
    assert_eq!(ended.compiled.as_deref(), Ok("the notes do not answer that"));
    let ended = run_both(MATCHED, QUOTES_THE_CONTEXT);
    assert_eq!(ended.interpreted.as_deref(), Ok("answer: beta gamma delta epsilon"));
    assert_eq!(ended.compiled.as_deref(), Ok("answer: beta gamma delta epsilon"));
}
