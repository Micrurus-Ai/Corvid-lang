//! B51 N3c: a prompt routed to an imported GGUF model. The import is a
//! model prompts route to, by the name it is imported as; its answer is
//! traced like any model's, and a replay answers without reading its
//! weights. A typed answer, a prompt whose own words fill the context, and
//! calling the model directly are compile errors. The model is written in
//! the test.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_models::testing::TinyGguf;
use corvid_models::{GenerationSettings, LoadedModel};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::path::{Path, PathBuf};

const HEADER: &str = "import model \"models/tiny.gguf\" as local_chat effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n";

const SUMMARIZE: &str = "prompt summarize(text: String) -> String:\n    route:\n        _ -> local_chat\n    \"Summarize {text}\"\n\n";

fn project(main: &str, gguf: &TinyGguf) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    std::fs::write(dir.path().join("models").join("tiny.gguf"), gguf.write()).unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    (dir, path)
}

fn errors(main: &str, path: &Path) -> Vec<String> {
    match compile_to_ir_with_config_at_path(main, path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

fn opened(ir: &corvid_ir::IrFile) -> std::sync::Arc<corvid_models::GgufFile> {
    ir.imports
        .iter()
        .find_map(|import| match &import.model {
            Some(LoadedModel::Language(file)) => Some(file.clone()),
            _ => None,
        })
        .expect("the GGUF import was opened")
}

#[tokio::test]
async fn a_routed_prompt_is_answered_by_the_local_model_traced_and_replayed_without_it() {
    let main = format!("{HEADER}{SUMMARIZE}agent main() -> String:\n    return summarize(\"hello\")\n");
    // A small context bounds the answer, as a model's context always does.
    let (dir, path) = project(&main, &TinyGguf { context_length: 40, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let traces = dir.path().join("traces");
    let runtime = corvid_runtime::Runtime::builder().trace_to(&traces).build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let events = read_events_from_path(&trace).unwrap();
    let rendered = events
        .iter()
        .find_map(|e| match e {
            TraceEvent::LlmCall { model: Some(model), rendered: Some(rendered), .. } if model == "local_chat" => {
                Some(rendered.clone())
            }
            _ => None,
        })
        .expect("the call is traced under the name the model is imported as");
    assert!(rendered.starts_with("Summarize ") && rendered.contains("hello"), "{rendered}");
    // The answer is the model's own: the same file, given the same text in
    // its chat template, answers the same.
    let file = opened(&ir);
    let expected = file
        .generate(
            &file.prompt_text(&rendered).unwrap(),
            GenerationSettings { temperature: None, top_p: None, max_tokens: None, seed: 0 },
        )
        .unwrap()
        .text;
    match &answer {
        corvid_vm::Value::String(text) => assert_eq!(text.as_ref(), expected.as_str()),
        other => panic!("expected a String answer, got {other:?}"),
    }

    // A fresh compile opens a fresh file, whose weights a replay never reads.
    let replay_ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&replay_ir, None, vec![], &replay).await.expect("replays");
    assert_eq!(replayed.to_string(), answer.to_string());
    assert!(!opened(&replay_ir).weights_read(), "a replay answers without reading the weights");
}

#[test]
fn a_local_model_answers_text_for_now() {
    let main = format!(
        "{HEADER}prompt stars(text: String) -> Int:\n    route:\n        _ -> local_chat\n    \"Stars for {{text}}\"\n\nagent main() -> Int:\n    return stars(\"hello\")\n"
    );
    let (_dir, path) = project(&main, &TinyGguf::default());
    let found = errors(&main, &path);
    assert!(
        found.iter().any(|e| e.starts_with("[E0244]") && e.contains("answers `Int`") && e.contains("constrained to declared types")),
        "{found:#?}"
    );
}

#[test]
fn a_prompt_whose_own_words_fill_the_context_is_a_compile_error() {
    let words = "hello ".repeat(40);
    let main = format!(
        "{HEADER}prompt long(text: String) -> String:\n    route:\n        _ -> local_chat\n    \"{words}{{text}}\"\n\nagent main() -> String:\n    return long(\"x\")\n"
    );
    let (_dir, path) = project(&main, &TinyGguf { context_length: 32, ..TinyGguf::default() });
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0244]") && e.contains("context holds 32")), "{found:#?}");

    let (_dir, path) = project(&main, &TinyGguf { context_length: 4096, ..TinyGguf::default() });
    assert_eq!(errors(&main, &path), Vec::<String>::new(), "the same prompt fits a longer context");
}

#[test]
fn a_language_model_is_routed_to_never_called() {
    for body in ["local_chat(\"hello\")", "local_chat.generate(\"hello\")"] {
        let main = format!("{HEADER}agent main() -> Int:\n    x = {body}\n    return 1\n");
        let (_dir, path) = project(&main, &TinyGguf::default());
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0243]") && e.contains("route: _ -> local_chat")), "{body}: {found:#?}");
    }
}

#[test]
fn a_family_corvid_does_not_run_is_refused_at_the_import() {
    let main = format!("{HEADER}agent main() -> Int:\n    return 1\n");
    let (_dir, path) = project(&main, &TinyGguf { architecture: "falcon".into(), ..TinyGguf::default() });
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains("`falcon`")), "{found:#?}");
}

#[test]
fn a_budget_charges_the_prompt_the_import_declares() {
    let main = format!(
        "{HEADER}{SUMMARIZE}@budget($0.005)\nagent main() -> String:\n    return summarize(\"hello\")\n"
    );
    let (_dir, path) = project(&main, &TinyGguf::default());
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0250]")), "a $0.01 local prompt exceeds $0.005: {found:#?}");
}
