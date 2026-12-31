//! A `Stream<String>` prompt read by a `for` loop runs in a built binary
//! as it does on the interpreter (native streamed prompts NS-2): the same
//! pieces in the same order, the same recorded call and answer with its
//! chunk boundaries, the same failure at the same piece, and nothing
//! leaked, whether the loop reads the answer to its end or leaves early.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::process::Command;
use std::sync::{Arc, Mutex};

use corvid_driver::{build_or_get_cached_native_for_tests, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::llm::{LlmChunkStream, LlmRequestRef, LlmStreamChunk};
use corvid_runtime::{LlmResponse, Runtime, RuntimeError};
use corvid_trace_schema::{read_events_from_path, TraceEvent};

/// The stand-in model's stream, for the interpreter: each prompt's
/// answers in order, streamed in pieces of four characters, and cut after
/// `fails_after` pieces for a prompt named there. A built binary's
/// stand-in is given the same answers through its environment.
struct Pieces {
    replies: Mutex<HashMap<String, VecDeque<String>>>,
    fails_after: HashMap<String, usize>,
    /// The confidence each piece of a prompt's answer reports, in order.
    confidences: HashMap<String, Vec<f64>>,
    /// The confidence a prompt's whole answer reports, by the prompt's
    /// name or by `prompt@model` for one model's answers.
    answer_confidence: HashMap<String, f64>,
    /// How many whole answers were asked for.
    asked_whole: std::sync::atomic::AtomicUsize,
    /// The roles of each streamed request's messages, in order.
    roles_sent: Mutex<Vec<Vec<String>>>,
}

impl Pieces {
    fn new(replies: &[(&str, &[&str])]) -> Self {
        let replies = replies
            .iter()
            .map(|(prompt, answers)| (prompt.to_string(), answers.iter().map(|answer| answer.to_string()).collect()))
            .collect();
        Self { replies: Mutex::new(replies), fails_after: HashMap::new(), confidences: HashMap::new(), answer_confidence: HashMap::new(), asked_whole: Default::default(), roles_sent: Mutex::default() }
    }
}

impl corvid_runtime::LlmAdapter for Pieces {
    fn name(&self) -> &str {
        "env-mock-llm"
    }
    fn handles(&self, _model: &str) -> bool {
        true
    }
    /// A stand-in answers for every provider, as a built binary's does.
    fn precedes_local_models(&self) -> bool {
        true
    }
    fn call<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmResponse, RuntimeError>> + Send + 'a>> {
        self.asked_whole.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let answer = self.replies.lock().unwrap().get_mut(req.prompt).and_then(VecDeque::pop_front).unwrap_or_default();
        let confidence = self.answer_confidence.get(&format!("{}@{}", req.prompt, req.model)).or_else(|| self.answer_confidence.get(req.prompt)).copied();
        Box::pin(async move {
            // A whole answer written as a JSON object is the object, as a
            // model's structured answer is; anything else is text.
            let value = match serde_json::from_str::<serde_json::Value>(&answer) {
                Ok(object @ serde_json::Value::Object(_)) => object,
                _ => serde_json::Value::String(answer),
            };
            Ok(match confidence {
                Some(confidence) => LlmResponse::with_confidence(value, Default::default(), confidence),
                None => LlmResponse::new(value, Default::default()),
            })
        })
    }
    fn stream<'a>(
        &'a self,
        req: &'a LlmRequestRef<'a>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<LlmChunkStream, RuntimeError>> + Send + 'a>> {
        self.roles_sent.lock().unwrap().push(req.messages.iter().map(|message| message.role.clone()).collect());
        // A streamed answer is its text as written, in pieces.
        let answer = self.replies.lock().unwrap().get_mut(req.prompt).and_then(VecDeque::pop_front).unwrap_or_default();
        Box::pin(async move {
            let characters: Vec<char> = answer.chars().collect();
            let mut pieces: Vec<String> = characters.chunks(4).map(|piece| piece.iter().collect()).collect();
            if pieces.is_empty() {
                pieces.push(String::new());
            }
            let last = pieces.len() - 1;
            let mut chunks: Vec<Result<LlmStreamChunk, RuntimeError>> = pieces
                .into_iter()
                .enumerate()
                .map(|(index, delta)| {
                    let done = index == last;
                    Ok(LlmStreamChunk { delta, done, usage: done.then(Default::default), confidence: self.confidences.get(req.prompt).and_then(|each| each.get(index).copied()) })
                })
                .collect();
            if let Some(delivered) = self.fails_after.get(req.prompt) {
                chunks.truncate(*delivered);
                chunks.push(Err(RuntimeError::AdapterFailed { adapter: "env-mock-llm".into(), message: "the stream was cut".into() }));
            }
            Ok(Box::pin(futures::stream::iter(chunks)) as LlmChunkStream)
        })
    }
}

/// Each prompt's recorded calls and answers, in order. A streamed answer
/// is recorded when its last piece is read, which a loop that pulls each
/// piece reaches later than a producer that reads ahead, so the order is
/// compared within a prompt and not across prompts.
fn recorded(trace: &std::path::Path) -> BTreeMap<String, Vec<String>> {
    let mut by_prompt: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for event in read_events_from_path(trace).unwrap() {
        match event {
            TraceEvent::LlmCall { prompt, rendered, .. } => by_prompt.entry(prompt).or_default().push(format!("call {rendered:?}")),
            TraceEvent::LlmResult { prompt, result, chunk_boundaries, .. } => {
                by_prompt.entry(prompt).or_default().push(format!("result {result} at {chunk_boundaries:?}"))
            }
            _ => {}
        }
    }
    by_prompt
}

fn written(dir: &tempfile::TempDir, program: &str) -> std::path::PathBuf {
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let source = src.join("main.cor");
    std::fs::write(&source, program).unwrap();
    source
}

fn built(source: &std::path::Path, program: &str, ir: &corvid_ir::IrFile) -> std::path::PathBuf {
    corvid_test_paths::linked_test_tools_staticlib();
    build_or_get_cached_native_for_tests(source, program, ir, None).expect("native build").path
}

fn every_allocation_released(stderr: &str) {
    let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
    assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
}

/// A loop reads a streamed answer piece by piece on both tiers: to its
/// end, with a model call in its body, through a local, and without
/// reading the pieces. Each tier records the same call and the same
/// answer with the same chunk boundaries, and a recorded run replays in
/// the built binary with no model.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_answer_is_read_piece_by_piece_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nprompt shout(text: String) -> String:\n    \"\"\"Shout {text}\"\"\"\n\nagent main() -> String:\n    answer = \"\"\n    for piece in explain(\"tides\"):\n        answer = answer + \"[\" + piece + \"]\"\n    loud = \"\"\n    saved = explain(\"stars\")\n    for piece in saved:\n        loud = loud + shout(piece)\n    dots = \"\"\n    for piece in explain(\"suns\"):\n        dots = dots + \".\"\n    return answer + \"|\" + loud + \"|\" + dots\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a loop over a streamed prompt runs natively");

    let traces = tempfile::tempdir().unwrap();
    let adapter = Pieces::new(&[("explain", &["Tides rise.", "abcdef", "x y z"]), ("shout", &["A!", "B!"])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "[Tide][s ri][se.]|A!B!|..");
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(
        interpreted_record["explain"],
        [
            "call Some(\"Explain \\\"tides\\\"\")",
            "result \"Tides rise.\" at Some([4, 8, 11])",
            "call Some(\"Explain \\\"stars\\\"\")",
            "result \"abcdef\" at Some([4, 6])",
            "call Some(\"Explain \\\"suns\\\"\")",
            "result \"x y z\" at Some([4, 5])",
        ]
    );

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let replies = r#"{"explain": ["Tides rise.", "abcdef", "x y z"], "shout": ["A!", "B!"]}"#;
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", replies)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the same pieces");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers record the same calls, answers and chunk boundaries");

    // The recorded run replays in the binary at its recorded boundaries,
    // with no model to ask.
    let replayed = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_REPLAY_TRACE_PATH", &native_trace)
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_TEST_MOCK_LLM_REPLIES")
        .output()
        .unwrap();
    assert!(replayed.status.success(), "{}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim_end(), interpreted.as_ref(), "the recorded pieces replay");
}

/// A loop that leaves a stream early, by `break` or by `return`, has read
/// the same pieces on both tiers, and the built binary lets go of the
/// stream and of the piece it held.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loop_leaves_a_stream_early_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent first_piece(topic: String) -> String:\n    for piece in explain(topic):\n        return piece\n    return \"none\"\n\nagent main() -> String:\n    early = \"\"\n    for piece in explain(\"moons\"):\n        early = early + piece\n        if early.length() >= 8:\n            break\n    return early + \"|\" + first_piece(\"rain\")\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a loop that leaves a stream early runs natively");

    let adapter = Pieces::new(&[("explain", &["Moons orbit far away.", "Rain falls."])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "Moons or|Rain");

    let binary = built(&source, program, &ir);
    let native_trace = dir.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Moons orbit far away.", "Rain falls."]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the same pieces before leaving");

    // A run that left its streams early replays: what it read is recorded.
    let recorded: Vec<String> = std::fs::read_to_string(&native_trace).unwrap().lines().map(|line| line.chars().take(160).collect()).collect();
    let replayed = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_REPLAY_TRACE_PATH", &native_trace)
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_TEST_MOCK_LLM_REPLIES")
        .output()
        .unwrap();
    assert!(replayed.status.success(), "{}\n{recorded:#?}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim_end(), interpreted.as_ref(), "the pieces read before leaving replay");
}

/// A stream that fails midway fails inside the loop on both tiers: a
/// `try` around the agent that reads it takes the failure, and what the
/// loop had built is let go.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_cut_midway_is_caught_alike_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent read(topic: String) -> String:\n    answer = \"\"\n    for piece in explain(topic):\n        answer = answer + piece\n    return answer\n\nagent main() -> String:\n    return try read(\"tides\") else \"the stream was cut\"\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a `try` around a stream's loop runs natively");

    let mut adapter = Pieces::new(&[("explain", &["Tides rise."])]);
    adapter.fails_after.insert("explain".to_string(), 2);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "the stream was cut");

    let binary = built(&source, program, &ir);
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Tides rise."]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_TEST_MOCK_LLM_STREAM_FAILS_AFTER", r#"{"explain": 2}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers catch the cut stream");
}

/// A streamed answer that passes its prompt's `max_tokens` stops at the
/// same piece on both tiers, with the same reason: one rule in the
/// runtime holds both.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_answer_over_its_token_limit_stops_alike_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    with max_tokens 2\n    \"\"\"Explain {topic}\"\"\"\n\nagent main() -> String:\n    answer = \"\"\n    for piece in explain(\"tides\"):\n        answer = answer + piece\n    return answer\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a token limit on a streamed prompt runs natively");

    // Sixteen characters in four pieces: the third brings the answer to
    // three tokens, over the limit of two.
    let adapter = Pieces::new(&[("explain", &["abcdefghijklmnop"])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let failure = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the interpreter stops the stream").to_string();
    assert!(failure.contains("stream token limit exceeded: used 3 over limit 2"), "{failure}");

    let binary = built(&source, program, &ir);
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["abcdefghijklmnop"]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the binary stops the stream: {stderr}");
    assert!(stderr.contains("stream token limit exceeded: used 3 over limit 2"), "{stderr}");
}

/// Two arms of a `parallel:` block each read a stream at once on both
/// tiers: an arm that waits for its next piece lets the other run, and
/// each reads its own answer whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn parallel_arms_each_read_a_stream_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent read(topic: String) -> String:\n    answer = \"\"\n    for piece in explain(topic):\n        answer = answer + piece\n    return answer\n\nagent main() -> String:\n    parallel:\n        tides = read(\"tides\")\n        moons = read(\"moons\")\n    return tides + \"|\" + moons\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "arms that read streams run natively");

    // The arms ask at once, so both are given the same answer.
    let adapter = Pieces::new(&[("explain", &["Water rises.", "Water rises."])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "Water rises.|Water rises.");

    let binary = built(&source, program, &ir);
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Water rises.", "Water rises."]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers' arms read their answers whole");
}

/// A streamed prompt with a history sends its conversation alike on both
/// tiers: the history is cut oldest-first to fit the answering model's
/// declared context window, as a whole-answer call's is. The interpreter
/// once sent a streamed prompt its whole history whatever the window.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_conversation_is_fitted_to_its_window_on_both_tiers() {
    let program = "type AiMessage:
    role: String
    content: String

model tight:
    provider: openai
    name: \"tight-1\"
    capability: basic
    context_window: 40
    input_cost_per_million: $1
    output_cost_per_million: $2

prompt chat(history: List<AiMessage>, question: String) -> Stream<String>:
    requires: basic
    with max_tokens 10
    system: \"Be terse.\"
    user: \"{question}\"

agent main() -> String:
    past = [AiMessage(\"user\", \"What is the capital of France, the country in Europe?\"), AiMessage(\"assistant\", \"Paris is the capital of France.\"), AiMessage(\"user\", \"And of Spain?\")]
    answer = \"\"
    for piece in chat(past, \"Italy?\"):
        answer = answer + piece
    return answer
";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a streamed conversation runs natively");

    let adapter = Arc::new(Pieces::new(&[("chat", &["Rome."])]));
    let runtime = Runtime::builder().llm(adapter.clone()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "Rome.");
    let interpreted_roles = adapter.roles_sent.lock().unwrap().clone();
    // The oldest history message does not fit and is dropped.
    assert_eq!(interpreted_roles, [["system", "assistant", "user", "user"]]);

    let binary = built(&source, program, &ir);
    let requests = dir.path().join("requests.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"chat": ["Rome."]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());
    let native_roles: Vec<Vec<String>> = std::fs::read_to_string(&requests)
        .expect("the stand-in model wrote its requests")
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            request["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap().to_owned()).collect()
        })
        .collect();
    assert_eq!(native_roles, interpreted_roles, "both tiers send the same fitted conversation");
}

/// A streamed answer whose confidence falls below its prompt's
/// `min_confidence` stops at the same piece on both tiers, after the
/// pieces before it were read; a piece that reports no confidence has the
/// prompt's declared one. Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_answer_below_its_confidence_floor_stops_alike_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:
    with min_confidence 0.6
    \"\"\"Explain {topic}\"\"\"

agent read(topic: String) -> String:
    answer = \"\"
    for piece in explain(topic):
        answer = answer + piece
    return answer

agent main() -> String:
    sure = read(\"tides\")
    return sure + \"|\" + read(\"moons\")
";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "`min_confidence` on a streamed prompt runs natively");

    // Every piece of the first answer is sure enough, the second piece
    // reporting nothing; the second answer's third piece is not.
    let confidences = [0.9, 0.9, 0.3];
    let first = Pieces::new(&[("explain", &["abcdefgh"])]);
    let runtime = Runtime::builder().llm(Arc::new(first)).default_model("mock-1").build();
    let ir_sure = compile_to_ir_with_config_at_path(&program.replace("    return sure + \"|\" + read(\"moons\")", "    return sure"), &source, None).expect("program compiles");
    let sure = run_ir_with_runtime(&ir_sure, None, vec![], &runtime).await.expect("a sure answer is read whole");
    let corvid_driver::Value::String(sure) = sure else { panic!("a String, got {sure:?}") };
    assert_eq!(sure.as_ref(), "abcdefgh");

    let mut adapter = Pieces::new(&[("explain", &["abcdefghijkl", "abcdefghijkl"])]);
    adapter.confidences.insert("explain".to_string(), confidences.to_vec());
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let failure = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the interpreter stops the stream").to_string();
    assert!(failure.contains("stream confidence floor breached: actual 0.300 below required 0.600"), "{failure}");

    let binary = built(&source, program, &ir);
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["abcdefghijkl", "abcdefghijkl"]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_TEST_MOCK_LLM_STREAM_CONFIDENCE", r#"{"explain": [0.9, 0.9, 0.3]}"#)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the binary stops the stream: {stderr}");
    assert!(stderr.contains("stream confidence floor breached: actual 0.300 below required 0.600"), "{stderr}");

    // With no piece below the floor, the binary reads both answers whole.
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["abcdefgh", "ijkl"]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_TEST_MOCK_LLM_STREAM_CONFIDENCE", r#"{"explain": [0.9]}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "abcdefgh|ijkl");
}

/// A stream of typed items is read item by item on both tiers: records
/// and whole numbers, each decoded as its text completes, with the same
/// recorded call and answer. Native code once refused every stream that
/// was not text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn typed_items_are_read_as_they_complete_on_both_tiers() {
    let program = "type Review:\n    title: String\n    stars: Int\n\nprompt reviews(topic: String) -> Stream<Review>:\n    \"\"\"Review {topic}\"\"\"\n\nprompt scores(topic: String) -> Stream<Int>:\n    \"\"\"Score {topic}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for review in reviews(\"films\"):\n        out = out + review.to_json() + \";\"\n    high = \"\"\n    for score in scores(\"films\"):\n        if score > 2:\n            high = high + \"!\"\n    seen = \"\"\n    for review in reviews(\"books\"):\n        seen = seen + \".\"\n    return out + high + seen\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a stream of typed items runs natively");

    let films = r#"{"items":[{"title":"Up","stars":5},{"title":"Cars","stars":3}]}"#;
    let books = r#"{"items":[{"title":"Dune","stars":4}]}"#;
    let numbers = r#"{"items":[1,3,7]}"#;
    let traces = tempfile::tempdir().unwrap();
    let adapter = Pieces::new(&[("reviews", &[films, books]), ("scores", &[numbers])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), r#"{"stars":5,"title":"Up"};{"stars":3,"title":"Cars"};!!."#);
    let interpreted_record = recorded(runtime.tracer().path());

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let replies = serde_json::json!({ "reviews": [films, books], "scores": [numbers] }).to_string();
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", &replies)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the same items");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers record the same calls and answers");
}

/// An item that does not hold a value of the stream's item type fails the
/// stream on both tiers after the items before it were read, naming the
/// item's own place; a `try` takes the failure as an unusable reply.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_malformed_item_fails_the_stream_alike_on_both_tiers() {
    let reading = "type Review:\n    title: String\n    stars: Int\n\nprompt reviews(topic: String) -> Stream<Review>:\n    \"\"\"Review {topic}\"\"\"\n\nagent read(topic: String) -> String:\n    out = \"\"\n    for review in reviews(topic):\n        out = out + review.title\n    return out\n\n";
    let caught = format!("{reading}agent main() -> String:\n    return try read(\"films\") else \"unusable\"\n");
    let uncaught = format!("{reading}agent main() -> String:\n    return read(\"films\")\n");
    let answer = r#"{"items":[{"title":"Up","stars":5},{"title":"Cars","stars":"many"}]}"#;
    let replies = serde_json::json!({ "reviews": [answer] }).to_string();

    for (program, expected) in [(caught.as_str(), Some("unusable")), (uncaught.as_str(), None)] {
        let dir = tempfile::tempdir().unwrap();
        let source = written(&dir, program);
        let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()));
        let runtime = Runtime::builder().llm(Arc::new(Pieces::new(&[("reviews", &[answer])]))).default_model("mock-1").build();
        let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await;
        let binary = built(&source, program, &ir);
        let mut run = Command::new(&binary);
        run.env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", &replies)
            .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4");
        match expected {
            Some(expected) => {
                let corvid_driver::Value::String(interpreted) = interpreted.expect("the `try` takes the failure") else { panic!("a String") };
                assert_eq!(interpreted.as_ref(), expected);
                let output = run.env("CORVID_GC_TRIGGER", "1").env("CORVID_DEBUG_ALLOC", "1").output().unwrap();
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{stderr}");
                every_allocation_released(&stderr);
                assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), expected, "both tiers catch the malformed item");
            }
            None => {
                let failure = interpreted.expect_err("the interpreter fails the stream").to_string();
                assert!(failure.contains("prompt `reviews`: item 2 of the answer:"), "{failure}");
                let output = run.output().unwrap();
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert!(!output.status.success(), "the binary fails the stream: {stderr}");
                assert!(stderr.contains("prompt `reviews`: item 2 of the answer:"), "{stderr}");
            }
        }
    }
}

/// A streamed prompt with a clause that chooses its model from the whole
/// call (a `route`, `progressive` stages) is answered whole and read as a
/// stream of one item on both tiers, held to its limits first: an answer
/// over its `max_tokens`, or below its `min_confidence`, fails the stream
/// at its first item with the same reason. Native code once refused a
/// streamed prompt with any such clause.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_prompt_answered_whole_is_one_item_on_both_tiers() {
    let models = "model fast:\n    temperature: 0.2\n\nmodel careful:\n    temperature: 0.1\n\n";
    let whole = format!("{models}prompt routed(topic: String) -> Stream<String>:\n    route:\n        _ -> fast\n    \"\"\"Explain {{topic}}\"\"\"\n\nprompt staged(topic: String) -> Stream<String>:\n    progressive:\n        fast below 0.9\n        careful\n    \"\"\"Explain {{topic}}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in routed(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    for piece in staged(\"moons\"):\n        out = out + \"[\" + piece + \"]\"\n    return out\n");
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, &whole);
    let ir = compile_to_ir_with_config_at_path(&whole, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a streamed prompt with a route runs natively");

    let traces = tempfile::tempdir().unwrap();
    // The first stage's answer is sure enough to keep.
    let adapter = Pieces::new(&[("routed", &["Tides rise."]), ("staged", &["Moons orbit."])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "[Tides rise.][Moons orbit.]");
    let interpreted_record = recorded(runtime.tracer().path());

    let binary = built(&source, &whole, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"routed": ["Tides rise."], "staged": ["Moons orbit."]}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the answer as one item");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers record the same calls and answers");

    // An answer that breaks a limit fails the stream at its first item.
    for (clause, confidence, reason) in [
        ("    with max_tokens 2\n", None, "stream token limit exceeded: used 4 over limit 2"),
        ("    with min_confidence 0.6\n", Some(0.3), "stream confidence floor breached: actual 0.300 below required 0.600"),
    ] {
        let program = format!("{models}prompt routed(topic: String) -> Stream<String>:\n    route:\n        _ -> fast\n{clause}    \"\"\"Explain {{topic}}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in routed(\"tides\"):\n        out = out + piece\n    return out\n");
        let dir = tempfile::tempdir().unwrap();
        let source = written(&dir, &program);
        let ir = compile_to_ir_with_config_at_path(&program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()));
        let mut adapter = Pieces::new(&[("routed", &["abcdefghijklmnop"])]);
        if let Some(confidence) = confidence {
            adapter.answer_confidence.insert("routed".to_string(), confidence);
        }
        let runtime = Runtime::builder().llm(Arc::new(adapter)).build();
        let failure = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the interpreter fails the stream").to_string();
        assert!(failure.contains(reason), "{failure}");

        let binary = built(&source, &program, &ir);
        let mut run = Command::new(&binary);
        run.env("CORVID_TEST_MOCK_LLM", "1").env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"routed": ["abcdefghijklmnop"]}"#);
        if let Some(confidence) = confidence {
            run.env("CORVID_TEST_MOCK_LLM_CONFIDENCE", serde_json::json!({ "routed": confidence }).to_string());
        }
        let output = run.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "the binary fails the stream: {stderr}");
        assert!(stderr.contains(reason), "{stderr}");
    }
}

/// A streamed prompt's `escalate_to` hands an answer below its
/// `min_confidence` to the stronger model on both tiers: the same
/// selection and upgrade are recorded, the stronger model is sent the
/// prompt's text and the answer so far with its own sampling, and the
/// loop reads the stronger answer. An answer that is sure enough is not
/// escalated. Native code once refused the clause by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_weak_streamed_answer_is_escalated_alike_on_both_tiers() {
    let program = "model careful:\n    temperature: 0.1\n\nprompt explain(topic: String) -> Stream<String>:\n    with min_confidence 0.7\n    with escalate_to careful\n    \"\"\"Explain {topic}\"\"\"\n\nprompt steady(topic: String) -> Stream<String>:\n    with min_confidence 0.7\n    with escalate_to careful\n    \"\"\"Explain {topic}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in explain(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    for piece in steady(\"moons\"):\n        out = out + \"[\" + piece + \"]\"\n    return out\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "`escalate_to` on a streamed prompt runs natively");

    let recorded = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { prompt, model, rendered, sampling, .. } => {
                    Some(format!("{prompt}: call {model:?} {rendered:?} {}", sampling.map(|s| s.to_string()).unwrap_or_default()))
                }
                TraceEvent::LlmResult { prompt, result, .. } => Some(format!("{prompt}: result {result}")),
                TraceEvent::ModelSelected { prompt, model, .. } => Some(format!("{prompt}: selected {model}")),
                TraceEvent::StreamUpgrade { prompt, to_model, confidence_observed, threshold, partial, .. } => {
                    Some(format!("{prompt}: upgraded to {to_model} at {confidence_observed} below {threshold} from {partial}"))
                }
                _ => None,
            })
            .collect()
    };

    let traces = tempfile::tempdir().unwrap();
    // The first model is unsure of `explain` and sure of `steady`; the
    // stronger model is sure.
    let mut adapter = Pieces::new(&[("explain", &["Tid", "Tides rise."]), ("steady", &["Moons orbit."])]);
    adapter.answer_confidence.insert("explain@mock-1".to_string(), 0.3);
    adapter.answer_confidence.insert("explain@careful".to_string(), 0.9);
    adapter.answer_confidence.insert("steady".to_string(), 0.8);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    // An answer with a confidence below 1 carries it on the interpreter.
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "[Tides rise.][Moons orbit.]");
    let interpreted_record = recorded(runtime.tracer().path());
    assert!(interpreted_record.iter().any(|line| line == "explain: upgraded to careful at 0.3 below 0.7 from \"Tid\""), "{interpreted_record:#?}");
    assert!(
        interpreted_record.iter().any(|line| line.starts_with("explain: call Some(\"careful\") Some(\"Explain \\\"tides\\\"\\n\\nContinue from partial output:\\nTid\")")),
        "{interpreted_record:#?}"
    );
    assert!(!interpreted_record.iter().any(|line| line.starts_with("steady: upgraded")), "{interpreted_record:#?}");

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Tid", "Tides rise."], "steady": ["Moons orbit."]}"#)
        .env("CORVID_TEST_MOCK_LLM_CONFIDENCE", r#"{"explain@mock-1": 0.3, "explain@careful": 0.9, "steady": 0.8}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the stronger answer");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers select, upgrade and ask alike");
}

/// A streamed prompt honours a clause that acts on its finished answer:
/// a `cacheable` one is answered whole on both tiers, so its second call
/// is answered from the cache and the model is asked once. A text stream
/// once skipped `cacheable`, a `judged` guard, `calibrated` and
/// `cites strictly` on the interpreter, and native code refused them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cacheable_streamed_prompt_is_answered_from_the_cache_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    cacheable: true\n    \"\"\"Explain {topic}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in explain(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    for piece in explain(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    return out\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a cacheable streamed prompt runs natively");

    let adapter = Arc::new(Pieces::new(&[("explain", &["Tides rise.", "A second answer."])]));
    let runtime = Runtime::builder().llm(adapter.clone()).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "[Tides rise.][Tides rise.]", "the second call is the cached answer, read as one item");
    assert_eq!(adapter.asked_whole.load(std::sync::atomic::Ordering::SeqCst), 1, "the model is asked once");

    let binary = built(&source, program, &ir);
    let requests = dir.path().join("requests.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Tides rise.", "A second answer."]}"#)
        .env("CORVID_TEST_MOCK_LLM_REQUESTS", &requests)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers answer the second call from the cache");
    assert_eq!(std::fs::read_to_string(&requests).expect("the stand-in model wrote its requests").lines().count(), 1, "the binary asks the model once");
}

/// A `judged` guard on a streamed prompt runs on both tiers: the prompt
/// is answered whole, the judge scores the answer before any of it
/// reaches the loop, and an answer below the floor never does. Both tiers
/// ask the same questions in the same order. A text stream once skipped
/// its judge.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_judge_scores_a_streamed_answer_before_the_loop_reads_it_on_both_tiers() {
    let calls = |trace: &std::path::Path| -> Vec<String> {
        read_events_from_path(trace)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { prompt, .. } => Some(prompt),
                _ => None,
            })
            .collect()
    };
    // The judge scores 0.8: a floor of 0.5 passes the answer, 0.9 never.
    for (floor, passes) in [("0.5", true), ("0.9", false)] {
        let program = format!(
            "prompt explain(topic: String) -> Stream<String>:\n    with judged \"is polite\" min {floor}\n    \"\"\"Explain {{topic}}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in explain(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    return out\n"
        );
        let dir = tempfile::tempdir().unwrap();
        let source = written(&dir, &program);
        let ir = compile_to_ir_with_config_at_path(&program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a judged streamed prompt runs natively");

        let traces = tempfile::tempdir().unwrap();
        let adapter = corvid_runtime::MockAdapter::new("mock-1")
            .reply("explain", serde_json::json!("Tides rise."))
            .reply("__corvid_eval_judge", serde_json::json!({ "score": 0.8 }));
        let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
        let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await;
        let interpreted_calls = calls(runtime.tracer().path());
        assert!(interpreted_calls.iter().any(|prompt| prompt == "__corvid_eval_judge"), "floor {floor}: the judge is asked: {interpreted_calls:?}");

        let binary = built(&source, &program, &ir);
        let native_trace = traces.path().join("native.jsonl");
        let output = Command::new(&binary)
            .env("CORVID_TRACE_PATH", &native_trace)
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "explain": "Tides rise.", "__corvid_eval_judge": { "score": 0.8 } }).to_string())
            .env("CORVID_GC_TRIGGER", "1")
            .env("CORVID_DEBUG_ALLOC", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(calls(&native_trace), interpreted_calls, "floor {floor}: both tiers ask the same questions");
        if passes {
            let corvid_driver::Value::String(interpreted) = interpreted.expect("the answer passes its judge") else { panic!("a String") };
            assert_eq!(interpreted.as_ref(), "[Tides rise.]");
            assert!(output.status.success(), "{stderr}");
            every_allocation_released(&stderr);
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref());
        } else {
            let failure = interpreted.expect_err("an answer below the floor fails on the interpreter").to_string();
            assert!(failure.contains("judge"), "{failure}");
            assert!(!output.status.success(), "an answer below the floor fails in the binary: {stderr}");
            assert!(stderr.contains("judge"), "{stderr}");
            assert!(!String::from_utf8_lossy(&output.stdout).contains("Tides"), "none of a refused answer reaches the loop");
        }
    }
}

/// A streamed ensemble is held to its prompt's `min_confidence` and
/// `max_tokens` on both tiers alike: its confidence is the lowest
/// member's times the share that agreed, and its tokens are every
/// member's together. Two of three agreeing is at most two thirds, so a
/// floor of 0.8 fails the stream on both; three answers together are over
/// a limit one answer is under. Native code once checked the declared
/// confidence and no tokens, and let both through.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_ensemble_is_held_to_its_limits_on_both_tiers() {
    let models = "model a:\n    temperature: 0.1\n\nmodel b:\n    temperature: 0.5\n\nmodel c:\n    temperature: 0.9\n\n";
    let text_loop = "agent main() -> String:\n    out = \"\"\n    for piece in explain(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    return out\n";
    let typed_loop = "agent main() -> String:\n    out = \"\"\n    for step in explain(\"tides\"):\n        out = out + \"[\" + step.text + \"]\"\n    return out\n";
    let rise = serde_json::json!("Tides rise and fall twice daily.");
    let fall = serde_json::json!("Tides fall.");
    let agreed = serde_json::json!({ "items": [{ "text": "pack" }, { "text": "go" }] });
    let other = serde_json::json!({ "items": [{ "text": "stay" }] });
    let cases: [(&str, &str, &str, &serde_json::Value, &serde_json::Value); 4] = [
        ("Stream<String>", "    with min_confidence 0.8\n", text_loop, &rise, &fall),
        ("Stream<String>", "    with max_tokens 12\n", text_loop, &rise, &fall),
        ("Stream<Step>", "    with min_confidence 0.8\n", typed_loop, &agreed, &other),
        ("Stream<Step>", "    with max_tokens 12\n", typed_loop, &agreed, &other),
    ];
    for (reply, clause, body, winner, loser) in cases {
        let program = format!(
            "type Step:\n    text: String\n\n{models}prompt explain(topic: String) -> {reply}:\n    ensemble [a, b, c] vote majority\n{clause}    \"\"\"Explain {{topic}}\"\"\"\n\n{body}"
        );
        let dir = tempfile::tempdir().unwrap();
        let source = written(&dir, &program);
        let ir = compile_to_ir_with_config_at_path(&program, &source, None).expect("program compiles");
        assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a streamed ensemble with `{}` runs natively", clause.trim());
        let runtime = Runtime::builder()
            .llm(Arc::new(corvid_runtime::MockAdapter::new("a").reply("explain", winner.clone())))
            .llm(Arc::new(corvid_runtime::MockAdapter::new("b").reply("explain", loser.clone())))
            .llm(Arc::new(corvid_runtime::MockAdapter::new("c").reply("explain", winner.clone())))
            .build();
        let failure = run_ir_with_runtime(&ir, None, vec![], &runtime)
            .await
            .expect_err(&format!("the interpreter fails a {reply} ensemble with `{}`", clause.trim()))
            .to_string();
        let reason = failure
            .split("stream ")
            .nth(1)
            .map(|rest| format!("stream {}", rest.lines().next().unwrap_or_default()))
            .unwrap_or_else(|| panic!("the interpreter names a stream limit: {failure}"));

        let binary = built(&source, &program, &ir);
        let replies = serde_json::json!({ "explain@a": winner, "explain@b": loser, "explain@c": winner }).to_string();
        let output = Command::new(&binary)
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", replies)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "the binary fails a {reply} ensemble with `{}` as the interpreter does ({reason}): {stderr}", clause.trim());
        assert!(stderr.contains(&reason), "both tiers give the same reason, {reason:?}: {stderr}");
    }
}

/// A streamed prompt with an `ensemble` asks its members and votes on both
/// tiers, then the loop reads the winning answer as one item: each tier
/// records the same vote and the same calls. Native code once refused an
/// ensemble on a streamed prompt by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_ensemble_votes_before_the_loop_reads_it_on_both_tiers() {
    let program = "model a:\n    temperature: 0.1\n\nmodel b:\n    temperature: 0.5\n\nmodel c:\n    temperature: 0.9\n\nprompt explain(topic: String) -> Stream<String>:\n    ensemble [a, b, c] vote majority\n    \"\"\"Explain {topic}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in explain(\"tides\"):\n        out = out + \"[\" + piece + \"]\"\n    return out\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a streamed ensemble runs natively");

    // The vote in order, then every call sorted: the members are asked at
    // once, so their calls are recorded in any order.
    let recorded = |trace: &std::path::Path| -> (Vec<String>, Vec<String>) {
        let events = read_events_from_path(trace).unwrap();
        let votes = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::EnsembleVote { prompt, members, results, winner, agreement_rate, strategy, .. } => {
                    Some(format!("{prompt}: {members:?} answered {results:?}; {winner} won at {agreement_rate} by {strategy}"))
                }
                _ => None,
            })
            .collect();
        let mut calls: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::LlmCall { prompt, model, rendered, .. } => Some(format!("{prompt} {model:?} {}", rendered.clone().unwrap_or_default())),
                _ => None,
            })
            .collect();
        calls.sort();
        (votes, calls)
    };

    let traces = tempfile::tempdir().unwrap();
    let text = |value: &str| serde_json::json!(value);
    let runtime = Runtime::builder()
        .llm(Arc::new(corvid_runtime::MockAdapter::new("a").reply("explain", text("Tides rise."))))
        .llm(Arc::new(corvid_runtime::MockAdapter::new("b").reply("explain", text("Tides fall."))))
        .llm(Arc::new(corvid_runtime::MockAdapter::new("c").reply("explain", text("Tides rise."))))
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "[Tides rise.]", "two of three agree, and the loop reads the winner as one item");
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(interpreted_record.0.len(), 1, "one vote: {interpreted_record:#?}");

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain@a": "Tides rise.", "explain@b": "Tides fall.", "explain@c": "Tides rise."}"#)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the winning answer");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers ask and vote alike");

    // A stream of typed items with an ensemble: each member's whole answer
    // is the list of items, the vote picks the list most members gave, and
    // the loop reads it item by item, on both tiers alike.
    let typed = "type Step:\n    text: String\n\nmodel a:\n    temperature: 0.1\n\nmodel b:\n    temperature: 0.5\n\nmodel c:\n    temperature: 0.9\n\nprompt plan(goal: String) -> Stream<Step>:\n    ensemble [a, b, c] vote majority\n    \"\"\"Plan {goal}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for step in plan(\"a trip\"):\n        out = out + \"[\" + step.text + \"]\"\n    return out\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, typed);
    let ir = compile_to_ir_with_config_at_path(typed, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a streamed ensemble of typed items runs natively");
    let agreed = serde_json::json!({ "items": [{ "text": "pack" }, { "text": "go" }] });
    let other = serde_json::json!({ "items": [{ "text": "stay" }] });
    let traces = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .llm(Arc::new(corvid_runtime::MockAdapter::new("a").reply("plan", agreed.clone())))
        .llm(Arc::new(corvid_runtime::MockAdapter::new("b").reply("plan", other.clone())))
        .llm(Arc::new(corvid_runtime::MockAdapter::new("c").reply("plan", agreed.clone())))
        .trace_to(traces.path())
        .build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the interpreter runs a streamed ensemble of typed items");
    let interpreted = match interpreted {
        corvid_driver::Value::Grounded(grounded) => grounded.inner.get(),
        plain => plain,
    };
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "[pack][go]", "the agreed list, read item by item");
    let interpreted_record = recorded(runtime.tracer().path());
    assert_eq!(interpreted_record.0.len(), 1, "one vote: {interpreted_record:#?}");

    let binary = built(&source, typed, &ir);
    let native_trace = traces.path().join("native-typed.jsonl");
    let replies = serde_json::json!({ "plan@a": agreed, "plan@b": other, "plan@c": agreed }).to_string();
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", &replies)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the winning list");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers ask and vote alike");
}

/// A stream of typed items that names its model is answered whole and
/// read item by item on both tiers: the same items, records and whole
/// numbers, and the same recorded calls. An answer that is not a list of
/// items is refused alike. Native code once refused a typed stream with a
/// clause that needs its whole answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_typed_stream_answered_whole_is_read_item_by_item_on_both_tiers() {
    let program = "model fast:\n    temperature: 0.2\n\ntype Review:\n    title: String\n    stars: Int\n\nprompt reviews(topic: String) -> Stream<Review>:\n    route:\n        _ -> fast\n    \"\"\"Review {topic}\"\"\"\n\nprompt scores(topic: String) -> Stream<Int>:\n    route:\n        _ -> fast\n    \"\"\"Score {topic}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for review in reviews(\"films\"):\n        out = out + review.to_json() + \";\"\n    high = \"\"\n    for score in scores(\"films\"):\n        if score > 2:\n            high = high + \"!\"\n    seen = \"\"\n    for review in reviews(\"books\"):\n        seen = seen + \".\"\n        if seen.length() >= 1:\n            break\n    return out + high + seen\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a typed stream with a route runs natively");

    let films = serde_json::json!({ "items": [{ "title": "Up", "stars": 5 }, { "title": "Cars", "stars": 3 }] });
    let numbers = serde_json::json!({ "items": [1, 3, 7] });
    let traces = tempfile::tempdir().unwrap();
    let adapter = corvid_runtime::MockAdapter::new("fast")
        .reply("reviews", films.clone())
        .reply("scores", numbers.clone());
    let runtime = Runtime::builder().llm(Arc::new(adapter)).trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    let interpreted_record = recorded(runtime.tracer().path());

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    // Both calls of `reviews` are given the same answer, as the
    // interpreter's stand-in gives one answer per prompt.
    let replies = serde_json::json!({ "reviews": [films.clone(), films], "scores": [numbers] }).to_string();
    let output = Command::new(&binary)
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", &replies)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the same items");
    assert!(interpreted.contains(r#"{"stars":5,"title":"Up"};{"stars":3,"title":"Cars"};"#) && interpreted.ends_with("!!."), "{interpreted}");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers record the same calls and answers");

    // An answer that is not a list of items is refused on both tiers.
    let wrong = "model fast:\n    temperature: 0.2\n\nprompt scores(topic: String) -> Stream<Int>:\n    route:\n        _ -> fast\n    \"\"\"Score {topic}\"\"\"\n\nagent main() -> Int:\n    total = 0\n    for score in scores(\"films\"):\n        total = total + score\n    return total\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, wrong);
    let ir = compile_to_ir_with_config_at_path(wrong, &source, None).expect("program compiles");
    let adapter = corvid_runtime::MockAdapter::new("fast").reply("scores", serde_json::json!([1, 2]));
    let runtime = Runtime::builder().llm(Arc::new(adapter)).build();
    let failure = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the interpreter refuses the answer").to_string();
    assert!(failure.contains("a stream of items is answered as"), "{failure}");
    let binary = built(&source, wrong, &ir);
    let output = Command::new(&binary)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"scores": [[1, 2]]}"#)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the binary refuses the answer: {stderr}");
    assert!(stderr.contains("a stream of items is answered as"), "{stderr}");
}

/// A stream of typed items `with repair` is answered whole on both tiers,
/// so an answer with a malformed item is asked again before any item
/// reaches the loop: both tiers make the same two calls and read the
/// repaired items. Native code once refused the clause on a typed stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_typed_stream_is_repaired_whole_on_both_tiers() {
    let program = "type Review:\n    title: String\n    stars: Int\n\nprompt reviews(topic: String) -> Stream<Review>:\n    with repair 1\n    \"\"\"Review {topic}\"\"\"\n\nagent main() -> String:\n    out = \"\"\n    for review in reviews(\"films\"):\n        out = out + review.title + \";\"\n    return out\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a typed stream with a repair runs natively");

    // The first answer's second item has no whole number for its stars.
    let broken = r#"{"items":[{"title":"Up","stars":5},{"title":"Cars","stars":"many"}]}"#;
    let mended = r#"{"items":[{"title":"Up","stars":5},{"title":"Cars","stars":3}]}"#;
    let calls = |trace: &std::path::Path| -> usize {
        read_events_from_path(trace).unwrap().into_iter().filter(|event| matches!(event, TraceEvent::LlmCall { .. })).count()
    };
    let traces = tempfile::tempdir().unwrap();
    let adapter = Arc::new(Pieces::new(&[("reviews", &[broken, mended])]));
    let runtime = Runtime::builder().llm(adapter.clone()).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the repair succeeds");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "Up;Cars;", "no item of the broken answer reached the loop");
    assert_eq!(calls(runtime.tracer().path()), 2, "one call and one repair");

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let replies = serde_json::json!({ "reviews": [serde_json::from_str::<serde_json::Value>(broken).unwrap(), serde_json::from_str::<serde_json::Value>(mended).unwrap()] }).to_string();
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", &replies)
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the repaired items");
    assert_eq!(calls(&native_trace), 2, "the binary makes one call and one repair");
}

/// A stream left early is in the trace by the time the run returns. Its
/// call is recorded when its producer stops, and dropping a stream only
/// asks the producer to stop: on another thread it can stop after the run
/// has returned. Before a run waited for it, this trace sometimes had no
/// model call at all, and such a run could not be replayed. The scenario
/// is run many times, since one run loses the race only now and then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_left_early_is_in_the_trace_when_the_run_returns() {
    let program = "prompt explain(topic: String) -> Stream<String>:
    \"\"\"Explain {topic}\"\"\"

agent main() -> String:
    early = \"\"
    for piece in explain(\"moons\"):
        early = early + piece
        break
    return early
";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    for attempt in 0..300 {
        let traces = dir.path().join(format!("traces-{attempt}"));
        let adapter = Pieces::new(&[("explain", &["Moons orbit far away."])]);
        let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock").trace_to(&traces).build();
        let value = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
        assert_eq!(value, corvid_driver::Value::String("Moon".into()));
        // Read at once, with no turn given to any other task.
        left_early_call_recorded_before_completion(&only_trace(&traces), &format!("attempt {attempt}"));
    }
}

/// The one trace an interpreter run wrote into `traces`.
fn only_trace(traces: &std::path::Path) -> std::path::PathBuf {
    std::fs::read_dir(traces).unwrap().next().unwrap().unwrap().path()
}

/// The run traced in `trace` recorded the call of the stream it left early
/// once, with its result before the run's completion, so a replay finds it.
fn left_early_call_recorded_before_completion(trace: &std::path::Path, label: &str) {
    let events = corvid_trace_schema::read_events_from_path(trace).unwrap();
    let usage = events
        .iter()
        .filter(|event| matches!(event, corvid_trace_schema::TraceEvent::HostEvent { name, .. } if name == "llm.usage"))
        .count();
    let result_at = events.iter().position(|event| matches!(event, corvid_trace_schema::TraceEvent::LlmResult { .. }));
    let completed_at = events.iter().position(|event| matches!(event, corvid_trace_schema::TraceEvent::RunCompleted { .. }));
    assert_eq!(usage, 1, "{label}: the abandoned call's usage is recorded before the run returns");
    let (Some(result_at), Some(completed_at)) = (result_at, completed_at) else {
        panic!("{label}: the trace lacks the call's result or the run's completion: {events:#?}");
    };
    assert!(result_at < completed_at, "{label}: the call's result comes before the run's completion");
}

/// Runs that leave streams early at the same time each wait for their own.
/// A run waits for the streams it left to record their calls before it
/// completes; that wait was once one list for the whole process, so a run
/// finishing first took another run's stopping stream to wait for, and the
/// other run, finding nothing left, completed before its call was recorded.
/// Each answer here is longer than the stream's buffer of sixteen pieces,
/// so its producer is still waiting to hand one over when the loop leaves,
/// and each run does a little more work after it leaves, so another run
/// finishes while its producer is still stopping.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn runs_leaving_streams_at_once_each_wait_for_their_own() {
    let program = "prompt explain(topic: String) -> Stream<String>:
    \"\"\"Explain {topic}\"\"\"

agent main() -> String:
    early = \"\"
    for piece in explain(\"moons\"):
        early = early + piece
        break
    total = 0
    for n in range(0, 200):
        total = total + n
    return early
";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = Arc::new(compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles"));
    // Twenty-eight pieces of four characters.
    let answer = "Moons orbit far away. ".repeat(5);
    for round in 0..100 {
        let runs: Vec<_> = (0..4)
            .map(|lane| {
                let ir = ir.clone();
                let answer = answer.clone();
                let traces = dir.path().join(format!("traces-{round}-{lane}"));
                tokio::spawn(async move {
                    let adapter = Pieces::new(&[("explain", &[answer.as_str()])]);
                    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock").trace_to(&traces).build();
                    let value = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
                    assert_eq!(value, corvid_driver::Value::String("Moon".into()));
                    left_early_call_recorded_before_completion(&only_trace(&traces), &format!("round {round}, run {lane}"));
                })
            })
            .collect();
        for run in runs {
            run.await.unwrap();
        }
    }
}

/// Stream budgets SB-1: a stream left early is recorded at an upper bound
/// of its cost on both tiers: its tokens bounded by the prompt's and the
/// received text's bytes, never $0. Each
/// tier bounds what it received: native code reads a piece when the loop
/// asks for it, and the interpreter reads up to its stream's backpressure
/// ahead, which it pays for too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stream_left_early_is_recorded_at_a_bound_on_both_tiers() {
    let program = "model pricey:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n    input_cost_per_million: $1000000\n    output_cost_per_million: $1000000\n\nprompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent main() -> String:\n    early = \"\"\n    for piece in explain(\"moons\"):\n        early = early + piece\n        break\n    return early\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");

    // The one `llm.usage` event of a run, and the text its call received.
    let recorded = |trace: &std::path::Path| -> (serde_json::Value, String) {
        let events = corvid_trace_schema::read_events_from_path(trace).unwrap();
        let usage: Vec<serde_json::Value> = events
            .iter()
            .filter_map(|event| match event {
                corvid_trace_schema::TraceEvent::HostEvent { name, payload, .. } if name == "llm.usage" => Some(payload.clone()),
                _ => None,
            })
            .collect();
        let received: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                corvid_trace_schema::TraceEvent::LlmResult { result, .. } => result.as_str().map(str::to_string),
                _ => None,
            })
            .collect();
        assert_eq!((usage.len(), received.len()), (1, 1), "one call");
        (usage[0].clone(), received[0].clone())
    };
    // Bounded by bytes, at $1 a token: the cost is the bytes' count.
    let check = |tier: &str, (usage, received): (serde_json::Value, String)| {
        // The test's model stand-ins bill nothing, so the figure counts as
        // known here; a billed provider's is marked `cost_bounded`, which the
        // runtime's own test holds.
        assert_eq!(usage["completion_tokens"], serde_json::json!(received.len()), "{tier}: the received text's bytes: {usage:#}");
        let prompt_tokens = usage["prompt_tokens"].as_u64().unwrap();
        assert!(prompt_tokens >= "Explain moons".len() as u64, "{tier}: {usage:#}");
        let cost = corvid_runtime::lineage::spend_from_json(&usage["cost_usd"]).expect("a cost");
        assert_eq!(cost.to_string(), (prompt_tokens + received.len() as u64).to_string(), "{tier}: never $0: {usage:#}");
        prompt_tokens
    };

    let traces = dir.path().join("traces");
    let adapter = Pieces::new(&[("explain", &["Moons orbit far away."])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("pricey").trace_to(&traces).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    assert_eq!(interpreted, corvid_driver::Value::String("Moon".into()));
    let interpreted_trace = only_trace(&traces);
    let interpreted_prompt = check("interpreter", recorded(&interpreted_trace));
    left_early_call_recorded_before_completion(&interpreted_trace, "interpreter");

    let binary = built(&source, program, &ir);
    let native_trace = dir.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "pricey")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Moons orbit far away."]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "Moon");
    let native = recorded(&native_trace);
    assert_eq!(native.1, "Moon", "native code read one piece before the loop left");
    assert_eq!(check("native", native), interpreted_prompt, "both tiers bound the same prompt");
    // Native code lets the stream go, and records its call, on the
    // program's own thread before the run returns, so its order holds too.
    left_early_call_recorded_before_completion(&native_trace, "native");
}

/// Native streamed prompts NS-6a: an agent hands a prompt's stream to its
/// caller, through another agent too, and the caller reads it, to its end
/// or leaving early; a stream handed back and never read is let go. Both
/// tiers read the same pieces and record the same calls, and the recorded
/// run replays in the binary.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_returns_a_stream_its_caller_reads_on_both_tiers() {
    let program = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent opened(topic: String) -> Stream<String>:\n    return explain(topic)\n\nagent passed_on(topic: String) -> Stream<String>:\n    return opened(topic)\n\nagent unread(topic: String) -> Int:\n    kept = opened(topic)\n    return 1\n\nagent main() -> String:\n    whole = \"\"\n    for piece in passed_on(\"tides\"):\n        whole = whole + piece\n    early = \"\"\n    for piece in opened(\"moons\"):\n        early = early + piece\n        break\n    return whole + \"|\" + early + \"|\" + unread(\"rain\").to_string()\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a stream an agent returns runs natively");

    let traces = dir.path().join("traces");
    let adapter = Pieces::new(&[("explain", &["Tides rise and fall.", "Moons orbit far away.", "Rain falls."])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(&traces).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "Tides rise and fall.|Moon|1");

    let binary = built(&source, program, &ir);
    let native_trace = dir.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"explain": ["Tides rise and fall.", "Moons orbit far away.", "Rain falls."]}"#)
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the same pieces");
    let native_calls = recorded(&native_trace);
    // Each stream is recorded with what its reader took: the whole answer,
    // the piece read before leaving, and nothing for the stream let go.
    let results: Vec<&String> = native_calls["explain"].iter().filter(|entry| entry.starts_with("result")).collect();
    assert_eq!(
        results,
        vec!["result \"Tides rise and fall.\" at Some([4, 8, 12, 16, 20])", "result \"Moon\" at Some([4])", "result \"\" at Some([])"],
        "{native_calls:#?}"
    );

    let replayed = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_REPLAY_TRACE_PATH", &native_trace)
        .env_remove("CORVID_TEST_MOCK_LLM")
        .env_remove("CORVID_TEST_MOCK_LLM_REPLIES")
        .output()
        .unwrap();
    assert!(replayed.status.success(), "{}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim_end(), interpreted.as_ref(), "the recorded run replays");
}

/// NS-6a for a stream of typed items: an agent returns `Stream<Review>`,
/// and its caller reads the items, on both tiers alike.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_returns_a_stream_of_typed_items_on_both_tiers() {
    let program = "type Review:\n    title: String\n    stars: Int\n\nprompt reviews(topic: String) -> Stream<Review>:\n    \"\"\"Review {topic}\"\"\"\n\nagent opened(topic: String) -> Stream<Review>:\n    return reviews(topic)\n\nagent main() -> String:\n    out = \"\"\n    for review in opened(\"films\"):\n        out = out + review.title + \";\"\n    return out\n";
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a returned stream of typed items runs natively");

    let films = r#"{"items":[{"title":"Up","stars":5},{"title":"Cars","stars":3}]}"#;
    let traces = tempfile::tempdir().unwrap();
    let adapter = Pieces::new(&[("reviews", &[films])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").trace_to(traces.path()).build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };
    assert_eq!(interpreted.as_ref(), "Up;Cars;");
    let interpreted_record = recorded(runtime.tracer().path());

    let binary = built(&source, program, &ir);
    let native_trace = traces.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::json!({ "reviews": [films] }).to_string())
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers read the same items");
    assert_eq!(recorded(&native_trace), interpreted_record, "both tiers record the same calls and answers");
}

/// Runs `program` on both tiers, with `replies` as each prompt's answers
/// and `fails_after` cutting one prompt's stream: the same output, every
/// native allocation released, and the native run's trace replayed in the
/// binary to the same output. Returns the output.
async fn alike_on_both_tiers(program: &str, replies: &[(&str, &[&str])], fails_after: Option<(&str, usize)>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "runs natively");

    let mut adapter = Pieces::new(replies);
    if let Some((prompt, after)) = fails_after {
        adapter.fails_after.insert(prompt.to_string(), after);
    }
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("mock-1").build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("interpreter run");
    let corvid_driver::Value::String(interpreted) = interpreted else { panic!("a String, got a {}", interpreted.type_name()) };

    let binary = built(&source, program, &ir);
    let native_trace = dir.path().join("native.jsonl");
    let replies_json: serde_json::Map<String, serde_json::Value> =
        replies.iter().map(|(prompt, answers)| (prompt.to_string(), serde_json::json!(answers))).collect();
    let mut command = Command::new(&binary);
    command
        .env("CORVID_MODEL", "mock-1")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", serde_json::Value::Object(replies_json).to_string())
        .env("CORVID_TEST_MOCK_LLM_STREAM_CHARS", "4")
        .env("CORVID_GC_TRIGGER", "1")
        .env("CORVID_DEBUG_ALLOC", "1");
    if let Some((prompt, after)) = fails_after {
        command.env("CORVID_TEST_MOCK_LLM_STREAM_FAILS_AFTER", serde_json::json!({ prompt: after }).to_string());
    }
    let output = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    every_allocation_released(&stderr);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), interpreted.as_ref(), "both tiers give the same answer");

    if fails_after.is_none() && !replies.is_empty() {
        let replayed = Command::new(&binary)
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_REPLAY_TRACE_PATH", &native_trace)
            .env_remove("CORVID_TEST_MOCK_LLM")
            .env_remove("CORVID_TEST_MOCK_LLM_REPLIES")
            .output()
            .unwrap();
        assert!(replayed.status.success(), "{}", String::from_utf8_lossy(&replayed.stderr));
        assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim_end(), interpreted.as_ref(), "the recorded run replays");
    }
    interpreted.to_string()
}

/// NS-6b-2: a streaming agent's `yield` runs natively. Its body runs as
/// its reader asks for items, read whole or left early.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streaming_agent_is_read_whole_and_left_early_on_both_tiers() {
    let program = "agent counting(limit: Int, label: String) -> Stream<String>:\n    n = 1\n    while n <= limit:\n        yield label + n.to_string()\n        n = n + 1\n\nagent main() -> String:\n    out = \"\"\n    for piece in counting(3, \"item\"):\n        out = out + piece + \";\"\n    early = \"\"\n    for piece in counting(10, \"x\"):\n        early = early + piece\n        break\n    return out + early\n";
    assert_eq!(alike_on_both_tiers(program, &[], None).await, "item1;item2;item3;x1");
}

/// A streaming agent that asks a model for each item, and one that passes
/// on another stream's pieces.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streaming_agent_calls_models_and_relays_streams_on_both_tiers() {
    let per_item = "prompt title(topic: String) -> String:\n    \"\"\"Title {topic}\"\"\"\n\nagent headlines(topics: List<String>) -> Stream<String>:\n    for topic in topics:\n        yield title(topic)\n\nagent main() -> String:\n    out = \"\"\n    for t in headlines([\"tides\", \"moons\"]):\n        out = out + t + \";\"\n    return out\n";
    assert_eq!(alike_on_both_tiers(per_item, &[("title", &["Tides", "Moons"])], None).await, "Tides;Moons;");

    let relayed = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent marked(topic: String) -> Stream<String>:\n    for piece in explain(topic):\n        yield \"[\" + piece + \"]\"\n\nagent main() -> String:\n    out = \"\"\n    for piece in marked(\"tides\"):\n        out = out + piece\n    return out\n";
    assert_eq!(alike_on_both_tiers(relayed, &[("explain", &["Tides rise."])], None).await, "[Tide][s ri][se.]");
}

/// A stream cut inside a streaming agent's body fails its reader, where a
/// `try` catches it; and readers on `parallel:` arms each read a streaming
/// agent at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streaming_agent_fails_into_its_reader_and_runs_on_arms_on_both_tiers() {
    let relay = "prompt explain(topic: String) -> Stream<String>:\n    \"\"\"Explain {topic}\"\"\"\n\nagent relay(topic: String) -> Stream<String>:\n    for piece in explain(topic):\n        yield piece\n\nagent read(topic: String) -> String:\n    answer = \"\"\n    for piece in relay(topic):\n        answer = answer + piece\n    return answer\n\n";
    let caught = format!("{relay}agent main() -> String:\n    return try read(\"tides\") else \"the stream was cut\"\n");
    assert_eq!(alike_on_both_tiers(&caught, &[("explain", &["Tides rise."])], Some(("explain", 2))).await, "the stream was cut");

    let on_arms = format!("{relay}agent main() -> String:\n    parallel:\n        tides = read(\"tides\")\n        moons = read(\"moons\")\n    return tides + \"|\" + moons\n");
    // Both arms ask the one prompt, and the stand-in model hands out its
    // answers in the order the calls arrive, which two arms running at
    // once do not fix. The answers are therefore the same text: this
    // shows one streaming agent read by two arms at once, and says nothing
    // about which arm asked first.
    assert_eq!(alike_on_both_tiers(&on_arms, &[("explain", &["Tides rise.", "Tides rise."])], None).await, "Tides rise.|Tides rise.");

    // Each arm reading its own streaming agent, over its own prompt, gets
    // its own stream whichever arm runs first.
    let one = |name: &str| {
        format!(
            "prompt explain_{name}() -> Stream<String>:
    \"\"\"Explain {name}\"\"\"

agent relay_{name}() -> Stream<String>:
    for piece in explain_{name}():
        yield piece

agent read_{name}() -> String:
    answer = \"\"
    for piece in relay_{name}():
        answer = answer + piece
    return answer

"
        )
    };
    let each_its_own = format!(
        "{}{}agent main() -> String:
    parallel:
        tides = read_tides()
        moons = read_moons()
    return tides + \"|\" + moons
",
        one("tides"),
        one("moons")
    );
    let replies: &[(&str, &[&str])] = &[("explain_tides", &["Tides rise."]), ("explain_moons", &["Moons orbit."])];
    assert_eq!(alike_on_both_tiers(&each_its_own, replies, None).await, "Tides rise.|Moons orbit.");
}

/// NS-6b-3: a streaming agent's body is held to its own `@budget` as it
/// spends, on both tiers alike. Each `title` call costs about $18 here (its tokens bounded by
/// bytes, at $1 a token), so a $30 budget stops the body at the second
/// item's call. Before, the body's model calls reached no budget on the
/// interpreter: only the chunks it yielded were counted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streaming_agents_model_calls_are_held_to_its_budget() {
    let program = "model pricey:\n    provider: anthropic\n    name: \"claude-haiku-4-5\"\n    input_cost_per_million: $1000000\n    output_cost_per_million: $1000000\n\nprompt title(topic: String) -> String:\n    \"\"\"Title {topic}\"\"\"\n\n@budget($30)\nagent headlines() -> Stream<String>:\n    for topic in [\"tides\", \"moons\", \"rain\"]:\n        yield title(topic)\n\nagent main() -> String:\n    out = \"\"\n    for t in headlines():\n        out = out + t + \";\"\n    return out\n";
    let ir = corvid_driver::compile_to_ir(program).unwrap_or_else(|d| panic!("{d:#?}"));
    let adapter = Pieces::new(&[("title", &["Tides", "Moons", "Rain"])]);
    let runtime = Runtime::builder().llm(Arc::new(adapter)).default_model("pricey").build();
    let failure = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("the body passes its budget").to_string();
    assert!(failure.contains("budget"), "{failure}");
    let calls = runtime.llm_usage_records().into_iter().filter(|record| record.prompt == "title").count();
    assert_eq!(calls, 2, "the body stopped at the call that passed its budget: {failure}");

    // NS-6b-3b: the binary stops at the same call. Its answers report no
    // tokens either, so both tiers bound them by the same bytes, and the
    // second call passes $30 on each.
    let dir = tempfile::tempdir().unwrap();
    let source = written(&dir, program);
    let ir = compile_to_ir_with_config_at_path(program, &source, None).expect("program compiles");
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "a streaming agent with a budget runs natively");
    let binary = built(&source, program, &ir);
    let native_trace = dir.path().join("native.jsonl");
    let output = Command::new(&binary)
        .env("CORVID_MODEL", "pricey")
        .env("CORVID_TRACE_PATH", &native_trace)
        .env("CORVID_TEST_MOCK_LLM", "1")
        .env("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"title": ["Tides", "Moons", "Rain"]}"#)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the binary stops at the budget: {stderr}");
    assert!(stderr.contains("budget"), "{stderr}");
    let native_calls = read_events_from_path(&native_trace)
        .unwrap()
        .into_iter()
        .filter(|event| matches!(event, TraceEvent::HostEvent { name, payload, .. } if name == "llm.usage" && payload["prompt"] == "title"))
        .count();
    assert_eq!(native_calls, 2, "the binary stopped at the same call: {stderr}");
}
