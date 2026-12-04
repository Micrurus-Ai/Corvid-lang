//! B51 N3c: a prompt routed to an imported GGUF model. The import is a
//! model prompts route to, by the name it is imported as; its answer is
//! traced like any model's, and a replay answers without reading its
//! weights. A typed answer is generated held to its type. A typed stream is
//! asked for every item, as `{"items": [...]}`, and yields each. A prompt whose own words fill the context
//! and calling the model directly are compile errors. The model is written in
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
    // The result names what generated it, since engines and devices round
    // differently.
    let (engine, device) = events
        .iter()
        .find_map(|e| match e {
            TraceEvent::LlmResult { model: Some(model), engine, device, .. } if model == "local_chat" => Some((engine.clone(), device.clone())),
            _ => None,
        })
        .expect("the result is traced");
    assert_eq!(engine.as_deref(), Some("candle"));
    assert!(matches!(device.as_deref(), Some("cpu" | "metal")), "{device:?}");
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

const REVIEW: &str = "type Review:\n    stars: Int\n    liked: Bool\n    tags: List<String>\n\n\
                      prompt judge(text: String) -> Review:\n    route:\n        _ -> local_chat\n    \"Judge {text}\"\n\n";

/// Generation constrained to declared types, G3: a typed prompt routed to
/// a local model answers a value of its type, generated held to the reply
/// schema hosted providers are sent; it is traced, and replayed without the
/// weights. The model's weights are random, so only the constraint makes
/// the answer a `Review`.
#[tokio::test]
async fn a_typed_prompt_answers_a_value_of_its_type_traced_and_replayed() {
    let main = format!("{HEADER}{REVIEW}agent main() -> Review:\n    return judge(\"hello\")\n");
    let (dir, path) = project(&main, &TinyGguf { context_length: 1024, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let traces = dir.path().join("traces");
    let runtime = corvid_runtime::Runtime::builder().trace_to(&traces).build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    // The same file, asked the same words and the shape line under the
    // same constraint, answers the same value.
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|t| (t.id, t)).collect();
    let judge = ir.prompts.iter().find(|p| p.name == "judge").unwrap();
    let schema = corvid_prompt_format::reply_schema(&judge.return_ty, &types).unwrap();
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
    let file = opened(&ir);
    let asked = format!("{rendered}{}", corvid_models::shape_instruction(&schema));
    let expected = file
        .generate_value(
            &file.prompt_text(&asked).unwrap(),
            GenerationSettings { temperature: None, top_p: None, max_tokens: None, seed: 0 },
            &corvid_models::OutputConstraint::new(&schema).unwrap(),
        )
        .unwrap()
        .text;
    let expected: serde_json::Value = serde_json::from_str(&expected).unwrap();
    assert!(matches!(answer, corvid_vm::Value::Struct(_)), "expected a Review, got {answer:?}");
    let fields = format!("{answer}");
    assert!(expected["stars"].is_i64() && expected["liked"].is_boolean() && expected["tags"].is_array(), "{expected}");
    assert!(fields.contains(&format!("stars: {}", expected["stars"])), "{fields} vs {expected}");
    assert!(fields.contains(&format!("liked: {}", expected["liked"])), "{fields} vs {expected}");

    let replay_ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&replay_ir, None, vec![], &replay).await.expect("replays");
    assert_eq!(replayed.to_string(), answer.to_string());
    assert!(!opened(&replay_ir).weights_read(), "a replay answers without reading the weights");
}

#[test]
fn a_typed_answer_whose_shape_fills_the_context_is_a_compile_error() {
    let main = format!("{HEADER}{REVIEW}agent main() -> Review:\n    return judge(\"hello\")\n");
    let (_dir, path) = project(&main, &TinyGguf { context_length: 40, ..TinyGguf::default() });
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0244]") && e.contains("context holds 40")), "{found:#?}");
}

/// A typed stream from a local model is asked for every item at once, as
/// `{"items": [Review, ...]}` held to that shape (typed prompt streams
/// TS-2), and yields each item, in order: the items the same file answers
/// to the same words under the same constraint. A replay yields the same
/// items without reading the weights.
#[tokio::test]
async fn a_typed_stream_yields_every_item_of_its_type_and_replays() {
    let main = format!(
        "{HEADER}{REVIEW}prompt judge_all(text: String) -> Stream<Review>:\n    route:\n        _ -> local_chat\n    \"Judge {{text}}\"\n\n\
         agent main() -> String:\n    seen = \"\"\n    \
         for review in judge_all(\"hello\"):\n        seen = seen + review.stars.to_string() + \";\"\n    \
         return seen\n"
    );
    let (dir, path) = project(&main, &TinyGguf { context_length: 1024, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let traces = dir.path().join("traces");
    let runtime = corvid_runtime::Runtime::builder().trace_to(&traces).build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|t| (t.id, t)).collect();
    let judge_all = ir.prompts.iter().find(|p| p.name == "judge_all").unwrap();
    let schema = corvid_prompt_format::prompt_reply_schema(&judge_all.return_ty, &types).unwrap();
    assert_eq!(schema["required"], serde_json::json!(["items"]), "asked for every item: {schema}");
    let rendered = read_events_from_path(&trace)
        .unwrap()
        .iter()
        .find_map(|e| match e {
            TraceEvent::LlmCall { prompt, rendered: Some(rendered), .. } if prompt == "judge_all" => Some(rendered.clone()),
            _ => None,
        })
        .unwrap();
    let file = opened(&ir);
    let asked = format!("{rendered}{}", corvid_models::shape_instruction(&schema));
    let expected = file
        .generate_value(
            &file.prompt_text(&asked).unwrap(),
            GenerationSettings { temperature: None, top_p: None, max_tokens: None, seed: 0 },
            &corvid_models::OutputConstraint::new(&schema).unwrap(),
        )
        .unwrap()
        .text;
    let expected: serde_json::Value = serde_json::from_str(&expected).unwrap();
    let stars: String = expected["items"].as_array().expect("a list of items").iter().map(|item| format!("{};", item["stars"])).collect();
    assert_eq!(answer, corvid_vm::Value::String(stars.clone().into()), "every item, in order");

    let replay_ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&replay_ir, None, vec![], &replay).await.expect("replays");
    assert_eq!(replayed, corvid_vm::Value::String(stars.into()));
    assert!(!opened(&replay_ir).weights_read(), "a replay answers without reading the weights");
}

/// A typed stream from a local model the program runs on by default is
/// streamed (typed prompt streams TS-2b): the model's text is handed on as
/// it is generated, and each item is yielded as its text closes. The items
/// are the ones the same constrained generation answers whole, and a replay
/// yields them again without the weights.
#[tokio::test]
async fn a_streamed_local_answer_yields_the_same_items_as_the_whole_answer() {
    let main = format!(
        "{HEADER}{REVIEW}prompt judge_all(text: String) -> Stream<Review>:\n    \"Judge {{text}}\"\n\n\
         agent main() -> String:\n    seen = \"\"\n    \
         for review in judge_all(\"hello\"):\n        seen = seen + review.stars.to_string() + \";\"\n    \
         return seen\n"
    );
    let (dir, path) = project(&main, &TinyGguf { context_length: 1024, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let traces = dir.path().join("traces");
    let runtime = corvid_runtime::Runtime::builder().trace_to(&traces).default_model("local_chat").build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let events = read_events_from_path(&trace).unwrap();
    let (rendered, bounds) = (
        events.iter().find_map(|e| match e {
            TraceEvent::LlmCall { prompt, rendered: Some(rendered), .. } if prompt == "judge_all" => Some(rendered.clone()),
            _ => None,
        }),
        events.iter().find_map(|e| match e {
            TraceEvent::LlmResult { prompt, chunk_boundaries: Some(bounds), .. } if prompt == "judge_all" => Some(bounds.clone()),
            _ => None,
        }),
    );
    assert!(bounds.expect("streamed, with its chunk boundaries").len() > 1, "handed on in pieces, not whole");
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|t| (t.id, t)).collect();
    let judge_all = ir.prompts.iter().find(|p| p.name == "judge_all").unwrap();
    let schema = corvid_prompt_format::prompt_reply_schema(&judge_all.return_ty, &types).unwrap();
    let file = opened(&ir);
    let asked = format!("{}{}", rendered.unwrap(), corvid_models::shape_instruction(&schema));
    let expected = file
        .generate_value(
            &file.prompt_text(&asked).unwrap(),
            GenerationSettings { temperature: None, top_p: None, max_tokens: None, seed: 0 },
            &corvid_models::OutputConstraint::new(&schema).unwrap(),
        )
        .unwrap()
        .text;
    let expected: serde_json::Value = serde_json::from_str(&expected).unwrap();
    let stars: String = expected["items"].as_array().unwrap().iter().map(|item| format!("{};", item["stars"])).collect();
    assert_eq!(answer, corvid_vm::Value::String(stars.clone().into()));

    let replay_ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).default_model("local_chat").build();
    let replayed = run_ir_with_runtime(&replay_ir, None, vec![], &replay).await.expect("replays");
    assert_eq!(replayed, corvid_vm::Value::String(stars.into()));
    assert!(!opened(&replay_ir).weights_read(), "a replay answers without reading the weights");
}

/// A typed stream's shape line counts against the model's context, as a
/// whole typed answer's does.
#[test]
fn a_typed_stream_whose_shape_fills_the_context_is_a_compile_error() {
    let main = format!(
        "{HEADER}{REVIEW}agent main() -> Review:\n    return judge(\"hello\")\n"
    );
    let (_dir, path) = project(&main, &TinyGguf { context_length: 40, ..TinyGguf::default() });
    let stream = main.replace("prompt judge(text: String) -> Review:", "prompt judge(text: String) -> Stream<Review>:")
        .replace("agent main() -> Review:\n    return judge(\"hello\")\n", "agent main() -> Int:\n    return 1\n");
    std::fs::write(&path, &stream).unwrap();
    let found = errors(&stream, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0244]") && e.contains("context holds 40")), "{found:#?}");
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

const MODULE: &str = "import model \"../models/tiny.gguf\" as local_chat effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n\
                      prompt summarize(text: String) -> String:\n    route:\n        _ -> local_chat\n    \"Summarize {text}\"\n\n\
                      public agent summary(text: String) -> String:\n    return summarize(text)\n";

fn with_module(main: &str, module: &str, gguf: &TinyGguf) -> (tempfile::TempDir, PathBuf) {
    let (dir, path) = project(main, gguf);
    std::fs::create_dir_all(dir.path().join("lib")).unwrap();
    std::fs::write(dir.path().join("lib").join("notes.cor"), module).unwrap();
    (dir, path)
}

/// An imported module imports its own GGUF model and routes its prompts to
/// it: answered by that model, traced under its name, replayed without its
/// weights.
#[tokio::test]
async fn an_imported_module_routes_its_prompts_to_its_own_language_model() {
    let main = "import \"./lib/notes\" use summary\n\nagent main() -> String:\n    return summary(\"hello\")\n";
    let (dir, path) = with_module(main, MODULE, &TinyGguf { context_length: 40, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    assert!(matches!(answer, corvid_vm::Value::String(_)), "{answer:?}");
    let events = read_events_from_path(&trace).unwrap();
    assert!(
        events.iter().any(|e| matches!(e, TraceEvent::LlmCall { model: Some(model), .. } if model == "local_chat")),
        "the call is traced under the name the module imports it as"
    );
    let replay_ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    assert_eq!(run_ir_with_runtime(&replay_ir, None, vec![], &replay).await.expect("replays").to_string(), answer.to_string());
    assert!(!opened(&replay_ir).weights_read(), "a replay answers without reading the weights");
}

/// Two files may each import a language model as `local_chat`: each
/// file's prompts are answered by its own, so a module's team names its
/// models without knowing the rest of the program's. Both calls are traced
/// under the alias alone.
#[tokio::test]
async fn two_files_may_each_import_a_language_model_under_one_name() {
    let module = MODULE.replace("../models/tiny.gguf", "../models/notes.gguf");
    let main = format!(
        "{HEADER}{SUMMARIZE}import \"./lib/notes\" use summary\n\nagent module_only() -> String:\n    return summary(\"hello\")\n\nagent own_only() -> String:\n    return summarize(\"hello\")\n"
    );
    let gguf = TinyGguf { context_length: 40, ..TinyGguf::default() };
    let (dir, path) = with_module(&main, &module, &gguf);
    std::fs::write(dir.path().join("models").join("notes.gguf"), gguf.write()).unwrap();
    assert_eq!(errors(&main, &path), Vec::<String>::new());

    // The model each file imported, told apart by the file that imports it.
    let model_of = |ir: &corvid_ir::IrFile, module: bool| {
        ir.imports
            .iter()
            .find_map(|import| match (&import.model, import.declared_in.is_some() == module) {
                (Some(LoadedModel::Language(file)), true) => Some(file.clone()),
                _ => None,
            })
            .expect("each file's model was opened")
    };
    for (agent, module_answers) in [("module_only", true), ("own_only", false)] {
        let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
        run_ir_with_runtime(&ir, Some(agent), vec![], &runtime).await.expect("runs");
        let trace = runtime.tracer().path().to_path_buf();
        drop(runtime);
        assert_eq!(model_of(&ir, true).weights_read(), module_answers, "{agent}: the module's prompt reaches the module's model");
        assert_eq!(model_of(&ir, false).weights_read(), !module_answers, "{agent}: the program's prompt reaches its own model");
        let events = read_events_from_path(&trace).unwrap();
        assert!(
            events.iter().any(|e| matches!(e, TraceEvent::LlmCall { model: Some(model), .. } if model == "local_chat")),
            "{agent}: traced under the alias alone"
        );
    }
}

/// A module's prompt is checked against the module's own model: one whose
/// words fill that model's context is refused, shown in the module's file.
#[test]
fn a_module_prompt_too_long_for_its_model_is_a_compile_error_in_the_module() {
    let main = "import \"./lib/notes\" use summary\n\nagent main() -> String:\n    return summary(\"hello\")\n";
    let long = MODULE.replace("\"Summarize {text}\"", &format!("\"{} {{text}}\"", "Summarize this carefully please. ".repeat(20)));
    let (_dir, path) = with_module(main, &long, &TinyGguf { context_length: 40, ..TinyGguf::default() });
    let diagnostics = compile_to_ir_with_config_at_path(main, &path, None).expect_err("refused");
    let refusal = diagnostics.iter().find(|d| d.code == "E0244").unwrap_or_else(|| panic!("{diagnostics:#?}"));
    assert!(refusal.message.contains("context holds 40"), "{}", refusal.message);
    let (file, _) = refusal.origin.as_ref().expect("shown in the module's file");
    assert!(file.ends_with("lib/notes.cor"), "{}", file.display());
}

/// A local model runs in this process and has no provider cache, so
/// `with provider_cache` on a prompt routed to one is refused (E0248).
#[test]
fn a_provider_cache_on_a_local_model_is_refused() {
    let main = format!(
        "{HEADER}prompt summarize(text: String) -> String:\n    route:\n        _ -> local_chat\n    with provider_cache\n    \"Summarize {{text}}\"\n\nagent main() -> String:\n    return summarize(\"hello\")\n"
    );
    let (_dir, path) = project(&main, &TinyGguf { context_length: 1024, ..TinyGguf::default() });
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0248]") && e.contains("local model `local_chat`")), "{found:#?}");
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

/// `with max_tokens N` bounds a `String` prompt's answer, as it does a
/// stream's: the answer is what the same file gives with that limit.
#[tokio::test]
async fn max_tokens_bounds_a_string_prompts_answer() {
    let main = format!(
        "{HEADER}prompt brief(text: String) -> String:\n    route:\n        _ -> local_chat\n    with max_tokens 3\n    \"Summarize {{text}}\"\n\nagent main() -> String:\n    return brief(\"hello\")\n"
    );
    let (dir, path) = project(&main, &TinyGguf { context_length: 512, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let rendered = read_events_from_path(&trace)
        .unwrap()
        .into_iter()
        .find_map(|e| match e {
            TraceEvent::LlmCall { rendered: Some(rendered), .. } => Some(rendered),
            _ => None,
        })
        .unwrap();
    let file = opened(&ir);
    let bounded = file
        .generate(&file.prompt_text(&rendered).unwrap(), GenerationSettings { temperature: None, top_p: None, max_tokens: Some(3), seed: 0 })
        .unwrap();
    assert!(bounded.answer_tokens <= 3, "{bounded:?}");
    match &answer {
        corvid_vm::Value::String(text) => assert_eq!(text.as_ref(), bounded.text.as_str()),
        other => panic!("{other:?}"),
    }
}

/// Native local models NL-4: a native build answers a prompt routed to the
/// GGUF model the program imports, placed beside the binary and registered
/// at startup, with the interpreter's own answer.
#[tokio::test]
async fn a_native_build_answers_a_routed_prompt_with_the_local_model() {
    let main = format!("{HEADER}{SUMMARIZE}agent main() -> String:\n    return summarize(\"hello\")\n");
    let (_dir, path) = project(&main, &TinyGguf { context_length: 40, ..TinyGguf::default() });
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    let interpreted = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");

    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let binary = built.output_path.expect("a binary");
    assert!(binary.parent().unwrap().join("models").join("tiny.gguf").exists(), "the model is placed beside the binary");
    let output = std::process::Command::new(&binary).output().expect("runs");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    let corvid_vm::Value::String(expected) = &interpreted else { panic!("text") };
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end_matches(['\r', '\n']), expected.as_ref());
}
