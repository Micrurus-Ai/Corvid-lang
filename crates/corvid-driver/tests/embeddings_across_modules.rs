//! An embedding that crosses a module boundary keeps its model.
//!
//! `Embedding<m>` in an imported module's signature is that module's model,
//! and embedding types compare by the model's identity, its provider and id,
//! not by the name each file gives it. So a vector from one model never
//! passes as another's through an import, and two names for the same
//! provider model make interchangeable vectors. A module's declared models
//! reach the runtime with its agents, and a model name means one model
//! across the program.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_vm::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const EFFECT: &str = "effect embedding_call:\n    cost: $0.00002\n\n";

fn model(name: &str, id: &str) -> String {
    format!("model {name}:\n    provider: openai\n    name: \"{id}\"\n    embeds: 2\n    effects: embedding_call\n\n")
}

fn storage() -> String {
    format!("{EFFECT}{}public agent meaning_of(text: String) -> Embedding<text_small>:\n    return text_small.embed(text)\n", model("text_small", "text-embedding-3-small"))
}

fn project(main: &str, storage: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("storage.cor"), storage).unwrap();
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

#[test]
fn a_vector_from_one_model_never_passes_as_anothers_through_an_import() {
    let main = format!("import \"./storage\" use meaning_of\n\n{EFFECT}{}agent mix(text: String) -> Embedding<other>:\n    return meaning_of(text)\n", model("other", "text-embedding-3-large"));
    let (_dir, path) = project(&main, &storage());
    let found = errors(&main, &path);
    assert!(
        found.iter().any(|e| e.contains("Embedding<other>") && e.contains("Embedding<text_small>")),
        "the two models are named: {found:#?}"
    );
}

#[test]
fn two_names_for_the_same_provider_model_are_one_model() {
    let main = format!(
        "import \"./storage\" use meaning_of\n\n{EFFECT}{}\
         database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\n\
         table Passage:\n    key id: String\n    meaning: Embedding<small>\n\n\
         agent keep(text: String) -> Embedding<small>:\n    return meaning_of(text)\n\n\
         agent store(text: String) -> String:\n    return match Passage.insert(Passage(text, meaning_of(text))):\n        Ok(p) -> p.id\n        Err(_) -> \"taken\"\n",
        model("small", "text-embedding-3-small")
    );
    let (_dir, path) = project(&main, &storage());
    assert_eq!(errors(&main, &path), Vec::<String>::new(), "the same provider model under another name");
}

#[test]
fn a_model_name_means_one_model_across_the_program() {
    let clash = format!("import \"./storage\" use meaning_of\n\n{EFFECT}{}agent f() -> Int:\n    return 1\n", model("text_small", "text-embedding-3-large"));
    let (_dir, path) = project(&clash, &storage());
    let found = errors(&clash, &path);
    assert!(
        found.iter().any(|e| e.starts_with("[E0341]") && e.contains("`text_small` is also declared, differently")),
        "{found:#?}"
    );
    // The same declaration in both files is one model.
    let same = format!("import \"./storage\" use meaning_of\n\n{EFFECT}{}agent f() -> Int:\n    return 1\n", model("text_small", "text-embedding-3-small"));
    let (_dir, path) = project(&same, &storage());
    assert_eq!(errors(&same, &path), Vec::<String>::new());
}

/// A module's declared model reaches the runtime with its agents, so a
/// call into the module embeds with the module's model.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_modules_model_answers_its_agents_calls() {
    use serde_json::json;
    use wiremock::matchers::{method, path as url_path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let main = "import \"./storage\" use meaning_of\n\nagent main() -> Embedding<text_small_here>:\n    return meaning_of(\"hello\")\n\n".to_string()
        + EFFECT
        + &model("text_small_here", "text-embedding-3-small");
    let (_dir, path) = project(&main, &storage());
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let declared: Vec<String> = corvid_runtime::model_declarations::model_declarations(&ir).into_iter().map(|d| d.name).collect();
    assert!(declared.contains(&"text_small".to_string()), "the module's model is declared to the runtime: {declared:?}");

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(url_path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": [0.6, 0.8] }] })))
        .mount(&server)
        .await;
    let runtime = corvid_runtime::Runtime::builder().build();
    let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 2, Arc::new(embedder));
    let vector = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("embeds through the module");
    assert!(matches!(vector, Value::Tensor(tensor) if tensor.shape == [2]));
}
