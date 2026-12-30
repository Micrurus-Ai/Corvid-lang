//! Native model inference N5a: `corvid.toml` chooses the engine that runs
//! each imported model, by the name the program imports it as. A model with
//! no entry runs on its pure-Rust backend. A choice Corvid cannot honor is
//! refused when the program is checked, never replaced by another, and a
//! misspelled table is an error, never ignored. With `--features
//! onnxruntime` and `CORVID_ONNXRUNTIME_LIBRARY`, a model runs on ONNX
//! Runtime, gives what tract gives, records its backend, and replays.
#![cfg(feature = "local-models")]

use corvid_driver::compile_to_ir_with_config_at_path;
use corvid_models::testing::{linear_model, WORD_TOKENIZER};
use corvid_types::CorvidConfig;
use std::path::{Path, PathBuf};

const MAIN: &str = "import model \"models/linear.onnx\" as scorer effects: local_inference\n\n\
                    effect local_inference:\n    cost: $0.01\n\n\
                    agent main() -> List<Float>:\n    return scorer(Tensor.float32([1.0, 1.0], [1, 2])).to_list()\n";

fn project(main: &str, toml: &str) -> (tempfile::TempDir, PathBuf, Option<CorvidConfig>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    std::fs::write(dir.path().join("models").join("linear.onnx"), linear_model()).unwrap();
    std::fs::write(dir.path().join("models").join("tokenizer.json"), WORD_TOKENIZER).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), toml).unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    let config = CorvidConfig::load_from_path(&dir.path().join("corvid.toml")).ok().flatten();
    (dir, path, config)
}

fn errors(main: &str, path: &Path, config: Option<&CorvidConfig>) -> Vec<String> {
    match compile_to_ir_with_config_at_path(main, path, config) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn a_choice_corvid_cannot_honor_is_refused_when_checked() {
    let cases = [
        ("[models.backends]\nscorer = \"onnxruntime\"\n", "needs the library to load"),
        ("[models.backends]\nscorrer = \"tract\"\n", "imports no model by that name; it imports `scorer`"),
        ("[models.backends]\nscorer = \"tensorrt\"\n", "names no backend"),
        ("[models.backends]\nscorer = \"onnxruntime\"\n\n[models.onnxruntime]\nlibrary = \"lib/missing.dylib\"\n", "does not exist"),
    ];
    for (toml, expected) in cases {
        let (_dir, path, config) = project(MAIN, toml);
        let found = errors(MAIN, &path, config.as_ref());
        assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains(expected)), "{toml}: {found:#?}");
    }

    // An engine is chosen for ONNX models only.
    let tokenizer = "import model \"models/tokenizer.json\" as tok\n\nagent main() -> Int:\n    return tok.count(\"a b\")\n";
    let (_dir, path, config) = project(tokenizer, "[models.backends]\ntok = \"onnxruntime\"\n");
    let found = errors(tokenizer, &path, config.as_ref());
    assert!(found.iter().any(|e| e.contains("chooses an engine for an ONNX or GGUF model")), "{found:#?}");

    // No entry: the pure-Rust backend, with nothing to configure.
    let (_dir, path, config) = project(MAIN, "[models]\n");
    assert_eq!(errors(MAIN, &path, config.as_ref()), Vec::<String>::new());
}

#[test]
fn a_misspelled_table_is_an_error_never_ignored() {
    // `backend`, not `backends`: the whole file would otherwise be dropped.
    let (_dir, path, _) = project(MAIN, "[models]\nbackend = { scorer = \"onnxruntime\" }\n");
    let found = errors(MAIN, &path, None);
    assert!(found.iter().any(|e| e.starts_with("[E0245]") && e.contains("backend")), "{found:#?}");
}

#[cfg(not(feature = "onnxruntime"))]
#[test]
fn a_corvid_without_onnx_runtime_refuses_the_choice_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("libonnxruntime.dylib");
    std::fs::write(&library, b"not loaded").unwrap();
    let toml = format!("[models.backends]\nscorer = \"onnxruntime\"\n\n[models.onnxruntime]\nlibrary = \"{}\"\n", library.display());
    let (_dir, path, config) = project(MAIN, &toml);
    let found = errors(MAIN, &path, config.as_ref());
    assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains("`onnxruntime`")), "{found:#?}");
}

/// N5b: `providers` names execution providers Corvid runs, each once.
#[cfg(feature = "onnxruntime")]
#[tokio::test]
async fn execution_providers_are_checked_by_name() {
    let library = std::env::var("CORVID_ONNXRUNTIME_LIBRARY")
        .expect("set CORVID_ONNXRUNTIME_LIBRARY to an ONNX Runtime library to test the onnxruntime backend");
    for (providers, expected) in [
        ("[\"tpu\"]", "not an execution provider Corvid runs; it runs `cpu`, `coreml`, `cuda`"),
        ("[\"cpu\", \"cpu\"]", "names `cpu` twice"),
        ("[]", "is empty"),
    ] {
        let toml = format!("[models.backends]\nscorer = \"onnxruntime\"\n\n[models.onnxruntime]\nlibrary = \"{library}\"\nproviders = {providers}\n");
        let (_dir, path, config) = project(MAIN, &toml);
        let found = errors(MAIN, &path, config.as_ref());
        assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains(expected)), "{providers}: {found:#?}");
    }
    let toml = format!("[models.backends]\nscorer = \"onnxruntime\"\n\n[models.onnxruntime]\nlibrary = \"{library}\"\nproviders = [\"cuda\", \"cpu\"]\n");
    let (_dir, path, config) = project(MAIN, &toml);
    assert_eq!(errors(MAIN, &path, config.as_ref()), Vec::<String>::new(), "names are checked when the program is; availability when it starts");
    // A provider the library lacks stops the run before it starts.
    if !cuda_in(&library) {
        let ir = compile_to_ir_with_config_at_path(MAIN, &path, config.as_ref()).unwrap();
        let runtime = corvid_runtime::Runtime::builder().build();
        let refused = corvid_driver::run_ir_with_runtime(&ir, None, vec![], &runtime).await.unwrap_err();
        assert!(refused.to_string().contains("no `cuda` execution provider"), "{refused}");
    }
}

/// Whether the library under test was built with CUDA, as only GPU builds
/// are: said by `CORVID_ONNXRUNTIME_HAS_CUDA`, never guessed.
#[cfg(feature = "onnxruntime")]
fn cuda_in(_library: &str) -> bool {
    std::env::var_os("CORVID_ONNXRUNTIME_HAS_CUDA").is_some()
}

#[cfg(feature = "onnxruntime")]
#[tokio::test]
async fn a_model_runs_on_onnx_runtime_records_its_backend_and_replays() {
    use corvid_driver::run_ir_with_runtime;
    use corvid_trace_schema::{read_events_from_path, TraceEvent};
    let library = std::env::var("CORVID_ONNXRUNTIME_LIBRARY")
        .expect("set CORVID_ONNXRUNTIME_LIBRARY to an ONNX Runtime library to test the onnxruntime backend");
    let toml = format!("[models.backends]\nscorer = \"onnxruntime\"\n\n[models.onnxruntime]\nlibrary = \"{library}\"\n");
    let (dir, path, config) = project(MAIN, &toml);
    let ir = compile_to_ir_with_config_at_path(MAIN, &path, config.as_ref()).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    assert_eq!(answer.to_string(), "[14.0, 26.0]", "what tract gives for the same input");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let events = read_events_from_path(&trace).unwrap();
    let backend = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, backend, .. } if model == "scorer" => Some(backend.clone()),
        _ => None,
    });
    assert_eq!(backend, Some(Some("onnxruntime".to_string())), "the trace records the engine");

    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays");
    assert_eq!(replayed.to_string(), answer.to_string());
}

/// N5c: a GGUF import names `llama-cpp`, or is refused by name in a corvid
/// built without it; an unknown GGUF backend is refused either way.
mod gguf {
    use super::*;
    use corvid_models::testing::TinyGguf;

    const CHAT: &str = "import model \"models/tiny.gguf\" as local_chat effects: local_inference\n\n\
                        effect local_inference:\n    cost: $0.01\n\n\
                        prompt greet(name: String) -> String:\n    route:\n        _ -> local_chat\n    \"Greet {name}\"\n\n\
                        agent main() -> String:\n    return greet(\"ana\")\n";

    fn chat_project(toml: &str) -> (tempfile::TempDir, PathBuf, Option<CorvidConfig>) {
        let (dir, path, _) = project(CHAT, toml);
        std::fs::write(dir.path().join("models").join("tiny.gguf"), TinyGguf { context_length: 512, ..TinyGguf::default() }.write()).unwrap();
        let config = CorvidConfig::load_from_path(&dir.path().join("corvid.toml")).ok().flatten();
        (dir, path, config)
    }

    #[test]
    fn an_unknown_gguf_backend_is_refused() {
        let (_dir, path, config) = chat_project("[models.backends]\nlocal_chat = \"onnxruntime\"\n");
        let found = errors(CHAT, &path, config.as_ref());
        assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains("`candle` (the default) or `llama-cpp`")), "{found:#?}");
    }

    #[cfg(not(feature = "llama-cpp"))]
    #[test]
    fn a_corvid_without_llama_cpp_refuses_it_by_name() {
        let (_dir, path, config) = chat_project("[models.backends]\nlocal_chat = \"llama-cpp\"\n");
        let found = errors(CHAT, &path, config.as_ref());
        assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains("`llama-cpp`")), "{found:#?}");
    }

    #[cfg(feature = "llama-cpp")]
    #[tokio::test]
    async fn a_prompt_routed_to_a_model_on_llama_cpp_answers_and_replays() {
        use corvid_driver::run_ir_with_runtime;
        let (dir, path, config) = chat_project("[models.backends]\nlocal_chat = \"llama-cpp\"\n");
        let ir = compile_to_ir_with_config_at_path(CHAT, &path, config.as_ref()).unwrap_or_else(|d| panic!("{d:#?}"));
        let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
        let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("answers on llama.cpp");
        let trace = runtime.tracer().path().to_path_buf();
        drop(runtime);
        // Two engines round differently, so over a long answer a near tie
        // can go either way; `gguf_llama_cpp.rs` checks a short greedy
        // answer agrees exactly. Here the answer is the model's own text.
        assert!(matches!(&answer, corvid_vm::Value::String(text) if !text.is_empty()), "{answer:?}");
        let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
        let engine = events.iter().find_map(|e| match e {
            corvid_trace_schema::TraceEvent::LlmResult { engine, .. } => engine.clone(),
            _ => None,
        });
        assert_eq!(engine.as_deref(), Some("llama-cpp"), "the trace names the engine");
        let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
        let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays");
        assert_eq!(replayed.to_string(), answer.to_string());
    }
}

/// Native local models NL-7: a native binary opens each model on the
/// backend the `corvid.toml` beside it chooses, through the opener the
/// checker uses, so a choice it cannot honor stops the binary before it
/// runs, with the checker's own message, never a silent fall-back to
/// another engine.
#[test]
fn a_native_binary_applies_the_backend_its_corvid_toml_chooses() {
    let (_dir, path, _) = project(MAIN, "[models]\n");
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let binary = built.output_path.expect("a binary");
    let run = || std::process::Command::new(&binary).output().expect("runs");
    let output = run();
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[14.0,26.0]");

    // The operator's own `corvid.toml`, named with `CORVID_CONFIG`, names a
    // backend Corvid does not run: refused at startup, as the checker
    // refuses it. (The file beside the binary is the one it was built
    // with, and a different one there is refused before any model opens.)
    let operators = binary.parent().unwrap().join("operator.toml");
    std::fs::write(&operators, "[models.backends]\nscorer = \"tensorrt\"\n").unwrap();
    let output = std::process::Command::new(&binary).env("CORVID_CONFIG", &operators).output().expect("runs");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("the model `scorer`") && stderr.contains("names no backend"), "{stderr}");
}

/// NL-7 with ONNX Runtime: a native build runs a model on the backend
/// `corvid.toml` chooses, with what tract gives.
#[cfg(feature = "onnxruntime")]
#[test]
fn a_native_binary_runs_a_model_on_onnx_runtime() {
    let library = std::env::var("CORVID_ONNXRUNTIME_LIBRARY")
        .expect("set CORVID_ONNXRUNTIME_LIBRARY to an ONNX Runtime library to test the onnxruntime backend");
    let toml = format!("[models.backends]\nscorer = \"onnxruntime\"\n\n[models.onnxruntime]\nlibrary = \"{library}\"\n");
    let (_dir, path, _) = project(MAIN, &toml);
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).output().expect("runs");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[14.0,26.0]", "what tract gives for the same input");
}

