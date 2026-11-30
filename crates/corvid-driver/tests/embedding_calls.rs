//! `text_small.embed(text)` (embeddings E1c): a declared embedding model,
//! called through its provider's embedder. Typed by the model, charged its
//! effects under `@budget`, traced as a model call, replayed without the
//! provider, and held to the model's `embeds: N`.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODEL: &str = "effect embedding_call:\n    cost: $0.00002\n\n\
                     model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 3\n    effects: embedding_call\n\n";

fn compile(main: &str) -> Result<corvid_ir::IrFile, Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    compile_to_ir_with_config_at_path(main, &file, None)
        .map_err(|diagnostics| diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect())
}

async fn embeddings_server(vector: serde_json::Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": vector }] })))
        .mount(&server)
        .await;
    server
}

fn embedder(server: &MockServer) -> Arc<corvid_runtime::rag::OpenAiEmbedder> {
    Arc::new(corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri()))
}

/// The vector comes from the provider, is read back with `values()`, is
/// traced as `text_small.embed`, and a replay answers it without the
/// provider.
#[tokio::test]
async fn an_embedding_is_made_traced_and_replayed_without_the_provider() {
    let main = format!("{MODEL}agent main() -> List<Float>:\n    meaning = text_small.embed(\"milk\")\n    return meaning.values()\n");
    let server = embeddings_server(json!([0.5, -0.25, 1.0])).await;
    let ir = compile(&main).unwrap_or_else(|e| panic!("{e:#?}"));
    let traces = tempfile::tempdir().unwrap();
    let runtime = corvid_runtime::Runtime::builder().trace_to(traces.path()).build();
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 3, embedder(&server));
    let answer = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    assert_eq!(answer.to_string(), "[0.5, -0.25, 1.0]");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    assert!(
        events.iter().any(|e| matches!(e, corvid_trace_schema::TraceEvent::ModelCall { model, format, .. } if model == "text_small.embed" && format == "embedding")),
        "the call is traced as an embedding"
    );

    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays");
    assert_eq!(replayed.to_string(), answer.to_string());
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the replay asked no provider");
}

/// A vector of another length than `embeds: N` is refused, never stored.
#[tokio::test]
async fn a_vector_of_the_wrong_length_fails_by_name() {
    let main = format!("{MODEL}agent main() -> List<Float>:\n    return text_small.embed(\"milk\").values()\n");
    let server = embeddings_server(json!([0.5, -0.25])).await;
    let ir = compile(&main).unwrap_or_else(|e| panic!("{e:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 3, embedder(&server));
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("refused").to_string();
    assert!(error.contains("a vector of 2 numbers") && error.contains("`embeds: 3`"), "{error}");
}

/// Without the provider's key, the call names the key.
#[tokio::test]
async fn an_embedding_without_its_providers_key_names_the_key() {
    let main = format!("{MODEL}agent main() -> List<Float>:\n    return text_small.embed(\"milk\").values()\n");
    let ir = compile(&main).unwrap_or_else(|e| panic!("{e:#?}"));
    if std::env::var("OPENAI_API_KEY").is_ok() {
        eprintln!("skipping: OPENAI_API_KEY is set, so a real call would be made");
        return;
    }
    let runtime = corvid_runtime::Runtime::builder().build();
    let error = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect_err("no key").to_string();
    assert!(error.contains("OPENAI_API_KEY"), "{error}");
}

#[test]
fn embed_is_checked() {
    let cases = [
        (format!("{MODEL}agent f() -> Embedding<text_small>:\n    return text_small.embed(42)\n"), "[E0208]", "the text `text_small.embed` embeds"),
        (format!("{MODEL}agent f() -> Int:\n    x = text_small.chat(\"hi\")\n    return 1\n"), "[E0243]", "a model has no `chat`"),
        (
            "model plain:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\nagent f() -> Int:\n    x = plain.embed(\"hi\")\n    return 1\n".to_string(),
            "[E0243]",
            "not an embedding model",
        ),
        (
            "model free:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 3\n\nagent f() -> Int:\n    x = free.embed(\"hi\")\n    return 1\n".to_string(),
            "[E0243]",
            "does not say `effects:`",
        ),
    ];
    for (main, code, expected) in cases {
        let found = compile(&format!("{main}\nagent main() -> Int:\n    return 1\n")).expect_err("refused");
        assert!(found.iter().any(|e| e.starts_with(code) && e.contains(expected)), "{expected}: {found:#?}");
    }
}

/// Each call is charged the effects the model names.
#[test]
fn a_budget_is_charged_each_embed_call() {
    let main = format!(
        "{MODEL}@budget($0.00003)\nagent main() -> Int:\n    a = text_small.embed(\"one\")\n    b = text_small.embed(\"two\")\n    return 1\n"
    );
    let found = compile(&main).expect_err("two calls at $0.00002 exceed $0.00003");
    assert!(found.iter().any(|e| e.starts_with("[E0250]")), "{found:#?}");
    let main = format!("{MODEL}@budget($0.00003)\nagent main() -> Int:\n    a = text_small.embed(\"one\")\n    return 1\n");
    assert!(compile(&main).is_ok(), "one call fits");
}
