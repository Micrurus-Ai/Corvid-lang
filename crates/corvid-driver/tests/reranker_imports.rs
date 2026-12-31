//! AI breadth B4: a cross-encoder folder imports as a reranker, and
//! `ranker.rerank(query, items, fn (item) -> text)` returns the items best
//! first, each with the reranker's score. Search results keep their row and
//! their sources with the new score; other items become `Ranked`. The call
//! is traced with the folder's SHA-256, the query and the texts, and a
//! replay serves the recorded scores. The model is the tiny cross-encoder
//! written in the test, which scores a passage by its words' weights.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_models::testing::TinyCrossEncoder;
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use corvid_vm::Value;
use std::path::{Path, PathBuf};

const HEADER: &str = "import model \"models/reranker\" as ranker effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.001\n\n\
                      type Note:\n    title: String\n    text: String\n\n";

fn project(main: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    TinyCrossEncoder::default().write(&dir.path().join("models/reranker"));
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

const NOTES: &str = "agent best() -> String:\n    notes = [Note(\"road\", \"The road climbs east into the hills\"), Note(\"river\", \"The river runs north to the sea\"), Note(\"none\", \"nothing here\")]\n    found = ranker.rerank(\"where does the river go\", notes, fn (n) -> n.text)\n    out = \"\"\n    for r in found:\n        out = out + r.item.title + \"=\" + r.score.to_string() + \" \"\n    return out\n\n\
                     agent words() -> String:\n    found = ranker.rerank(\"where\", [\"hills\", \"sea\", \"river\"], fn (w) -> w)\n    out = \"\"\n    for r in found:\n        out = out + r.item + \" \"\n    return out\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn items_come_back_best_first_traced_and_replayed() {
    let main = format!("{HEADER}{NOTES}");
    let (dir, path) = project(&main);
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let best = run_ir_with_runtime(&ir, Some("best"), vec![], &runtime).await.expect("reranks");
    assert_eq!(best, Value::String("river=10.5 road=1.125 none=0.0 ".into()));
    let trace = runtime.tracer().path().to_path_buf();
    let words = run_ir_with_runtime(&ir, Some("words"), vec![], &corvid_runtime::Runtime::builder().build()).await.expect("reranks text");
    assert_eq!(words, Value::String("river sea hills ".into()), "plain text is reranked too");
    drop(runtime);

    let events = read_events_from_path(&trace).unwrap();
    let call = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, inputs, format, .. } if model == "ranker.rerank" => Some((inputs.clone(), format.clone())),
        _ => None,
    });
    let (inputs, format) = call.expect("the call is traced as `ranker.rerank`");
    assert_eq!(format, "reranker");
    assert_eq!(inputs[0]["query"], "where does the river go");
    assert_eq!(inputs[0]["texts"].as_array().unwrap().len(), 3);

    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, Some("best"), vec![], &replay).await.expect("replays");
    assert_eq!(replayed, best, "a replay orders the items alike from the recorded scores");
}

/// Equal scores keep the items' order, so a run and its replay agree.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn equal_scores_keep_the_items_order() {
    let main = format!("{HEADER}agent ties() -> String:\n    found = ranker.rerank(\"q\", [\"b\", \"a\", \"c\"], fn (w) -> w)\n    out = \"\"\n    for r in found:\n        out = out + r.item\n    return out\n");
    let (_dir, path) = project(&main);
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let out = run_ir_with_runtime(&ir, Some("ties"), vec![], &corvid_runtime::Runtime::builder().build()).await.expect("reranks");
    assert_eq!(out, Value::String("bac".into()));
}

#[test]
fn a_rerank_is_typed_by_its_items() {
    let (_dir, path) = project(HEADER);
    // Records become `Ranked<Note>`; search results keep their type.
    let typed = format!(
        "{HEADER}agent a(q: String, notes: List<Note>) -> List<Ranked<Note>>:\n    return ranker.rerank(q, notes, fn (n) -> n.text)\n\n\
         agent b(q: String, found: List<Ranked<Note>>) -> List<Ranked<Note>>:\n    return ranker.rerank(q, found, fn (n) -> n.text)\n"
    );
    assert_eq!(errors(&typed, &path), Vec::<String>::new());

    for (body, expected) in [
        ("agent f(q: String, notes: List<Note>) -> Int:\n    x = ranker.score(q, notes)\n    return 1\n", "it has `rerank(query, items, fn (item) -> text)`"),
        ("agent f(q: String, notes: List<Note>) -> Int:\n    x = ranker.rerank(q, notes)\n    return 1\n", "expected 3"),
        ("agent f(q: String, note: Note) -> Int:\n    x = ranker.rerank(q, note, fn (n) -> n.text)\n    return 1\n", "takes the items as a `List`"),
        ("agent f(q: String, notes: List<Note>) -> Int:\n    x = ranker.rerank(q, notes, fn (n) -> 3)\n    return 1\n", "expected `String`, got `Int`"),
        ("agent f(notes: List<Note>) -> Int:\n    x = ranker.rerank(42, notes, fn (n) -> n.text)\n    return 1\n", "takes the query as `String`"),
        ("agent f(notes: List<Note>) -> Int:\n    x = ranker(notes)\n    return 1\n", "a reranker is used through"),
    ] {
        let main = format!("{HEADER}{body}");
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.contains(expected)), "{body}\n{found:#?}");
    }

    let over = format!("{HEADER}@budget($0.0005)\nagent f(q: String, notes: List<Note>) -> List<Ranked<Note>>:\n    return ranker.rerank(q, notes, fn (n) -> n.text)\n");
    assert!(errors(&over, &path).iter().any(|e| e.contains("budget")), "@budget charges the import's effects: {:#?}", errors(&over, &path));
}

/// A grounded table's search results are rescored and keep their sources,
/// so a prompt can still be required to cite them after a rerank.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_grounded_search_reranked_keeps_its_sources() {
    use serde_json::json;
    use wiremock::matchers::{body_partial_json, method, path as url_path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    for (text, vector) in [
        ("The river runs north to the sea", json!([0.6, 0.8])),
        ("The road climbs east into the hills", json!([0.8, 0.6])),
        ("where does the river go", json!([0.8, 0.6])),
    ] {
        Mock::given(method("POST"))
            .and(url_path("/v1/embeddings"))
            .and(body_partial_json(json!({ "input": [text] })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": vector }] })))
            .mount(&server)
            .await;
    }
    let dir = tempfile::tempdir().unwrap();
    TinyCrossEncoder::default().write(&dir.path().join("models/reranker"));
    let database = dir.path().join("notes.sqlite");
    let main = format!(
        "import model \"models/reranker\" as ranker effects: local_inference\n\n\
         effect local_inference:\n    cost: $0.001\n\n\
         effect embedding_call:\n    cost: $0.00002\n\n\
         model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 2\n    effects: embedding_call\n\n\
         database notes:\n    engine: sqlite\n    location: \"{}\"\n\n\
         table Chunk grounded:\n    key id: String\n    text: String\n    meaning: Embedding<text_small>\n\n\
         agent store(id: String, text: String) -> String:\n    return match Chunk.insert(Chunk(id, text, text_small.embed(text))):\n        Ok(c) -> c.id\n        Err(_) -> \"taken\"\n\n\
         agent best(q: String) -> List<Grounded<Ranked<Chunk>>>:\n    a = store(\"river\", \"The river runs north to the sea\")\n    b = store(\"road\", \"The road climbs east into the hills\")\n    found = Chunk.nearest(fn (c) -> c.meaning, text_small.embed(q)).take(2)\n    return ranker.rerank(q, found, fn (c) -> c.text)\n",
        database.to_string_lossy().replace('\\', "/")
    );
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &main).unwrap();
    let schemas = corvid_driver::table_schemas(&main, &path).unwrap_or_else(|d| panic!("{d:#?}"));
    let connection = rusqlite::Connection::open(&database).unwrap();
    corvid_runtime::tables::register_sqlite_collations(&connection).unwrap();
    for table in &schemas {
        connection.execute_batch(&corvid_runtime::tables::create_table_sql_on(table, corvid_runtime::tables::TableEngine::Sqlite)).unwrap();
    }
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 2, std::sync::Arc::new(embedder));
    let found = run_ir_with_runtime(&ir, Some("best"), vec![Value::String("where does the river go".into())], &runtime).await.expect("searches and reranks");
    let Value::List(found) = found else { panic!("a list") };
    let found = found.iter_cloned();
    // The search put the road first (closer embedding); the reranker puts
    // the river first, and each result still names its row as its source.
    let summary: Vec<(String, f64, bool)> = found
        .iter()
        .map(|result| {
            let Value::Grounded(grounded) = result else { panic!("still grounded: {result:?}") };
            let Value::Struct(ranked) = grounded.inner.get() else { panic!("ranked") };
            let Some(Value::Struct(row)) = ranked.get_field("item") else { panic!("a row") };
            let Some(Value::String(id)) = row.get_field("id") else { panic!("an id") };
            let Some(Value::Float(score)) = ranked.get_field("score") else { panic!("a score") };
            (id.to_string(), score, grounded.provenance.has_source(&format!("Chunk[\"{id}\"]")))
        })
        .collect();
    assert_eq!(summary, vec![("river".to_string(), 10.5, true), ("road".to_string(), 1.125, true)]);
}

/// A reranker whose score is not finite gave an unusable reply, as a local
/// ONNX model's non-finite answer is: `try ... else` runs the fallback,
/// where the run used to stop, and the run that caught it replays. A
/// finite score is unchanged. Native builds
/// refuse `rerank` and `try ... else` by name for now, so this half runs on
/// the interpreter only.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_score_that_is_not_finite_is_caught_by_try() {
    let main = format!(
        "{HEADER}agent ranked(query: String) -> String:\n    found = try ranker.rerank(query, [\"hills\", \"sea\", \"river\"], fn (w) -> w) else []\n    out = \"[\"\n    for r in found:\n        out = out + r.item + \" \"\n    return out + \"]\"\n\n\
         agent bare(query: String) -> String:\n    found = ranker.rerank(query, [\"hills\", \"sea\", \"river\"], fn (w) -> w)\n    return \"ranked\"\n"
    );
    let dir = tempfile::tempdir().unwrap();
    TinyCrossEncoder { infinite_word: Some("sea"), ..TinyCrossEncoder::default() }.write(&dir.path().join("models/reranker"));
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &main).unwrap();
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let traces = tempfile::tempdir().unwrap();
    let traced = corvid_runtime::Runtime::builder().trace_to(traces.path()).build();
    let caught = run_ir_with_runtime(&ir, Some("ranked"), vec![Value::String("where".into())], &traced).await.expect("the fallback runs");
    assert_eq!(caught, Value::String("[]".into()));
    // The unusable reply is the call's recorded result, so the run that
    // caught it replays and takes the fallback again.
    let trace = traced.tracer().path().to_path_buf();
    drop(traced);
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, Some("ranked"), vec![Value::String("where".into())], &replay).await.expect("the caught run replays");
    assert_eq!(replayed, caught);
    let runtime = corvid_runtime::Runtime::builder().build();

    let stopped = run_ir_with_runtime(&ir, Some("bare"), vec![Value::String("where".into())], &runtime).await.expect_err("without `try` the run stops");
    let message = stopped.to_string();
    assert!(
        message.contains("model `ranker.rerank`") && message.contains("a score (inf) for passage 2 that is not a finite number, which no Float can hold"),
        "{message}"
    );

    let (_finite, path) = project(&main);
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let ranked = run_ir_with_runtime(&ir, Some("ranked"), vec![Value::String("where".into())], &corvid_runtime::Runtime::builder().build()).await.expect("reranks");
    assert_eq!(ranked, Value::String("[river sea hills ]".into()), "a finite score is unchanged");
}
