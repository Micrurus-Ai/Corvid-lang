//! Embeddings E2c: `Table.nearest(fn (row) -> row.column, query)` ranks a
//! table's rows by cosine similarity to an embedding of the same model,
//! best first, as `List<Ranked<Row>>`: each result's `item` and `score`.
//! It composes with `.where(...)` before and `.take(n)` after, is exact
//! (ties keep key order), and a replay ranks the same rows without the
//! provider. It runs on SQLite and, when `CORVID_TEST_POSTGRES_URL` is set,
//! on PostgreSQL. Searching with another model's embedding is a compile error.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_vm::Value;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const MODELS: &str = "effect embedding_call:\n    cost: $0.00002\n\n\
                      model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 2\n    effects: embedding_call\n\n\
                      model other:\n    provider: openai\n    name: \"text-embedding-3-large\"\n    embeds: 2\n    effects: embedding_call\n\n";

fn program(settings: &str) -> String {
    format!(
        r#"{MODELS}database notes:
{settings}

table Passage:
    key id: String
    topic: String
    meaning: Embedding<text_small>
    later: Option<Embedding<text_small>>

agent remember(id: String, topic: String, text: String) -> String:
    return match Passage.insert(Passage(id, topic, text_small.embed(text), None)):
        Ok(p) -> p.id
        Err(_) -> "taken"

agent closest(question: String) -> List<Ranked<Passage>>:
    return Passage.nearest(fn (p) -> p.meaning, text_small.embed(question)).take(2)

agent closest_in(topic: String, question: String) -> List<Ranked<Passage>>:
    return Passage.where(fn (p) -> p.topic == topic).nearest(fn (p) -> p.meaning, text_small.embed(question)).take(5)

agent by_later(question: String) -> List<Ranked<Passage>>:
    return Passage.nearest(fn (p) -> p.later, text_small.embed(question))

agent described(found: List<Ranked<Passage>>) -> String:
    out = ""
    for r in found:
        out = out + r.item.id + "=" + r.score.to_string() + " "
    return out

agent main() -> String:
    a = remember("east", "maps", "east")
    b = remember("north", "maps", "north")
    c = remember("northeast", "food", "northeast")
    d = remember("west", "food", "west")
    return described(closest("north")) + "| " + described(closest_in("food", "north")) + "| " + described(by_later("north"))
"#
    )
}

/// Each text's vector: directions on the plane, so the closeness of each
/// pair is plain to read.
async fn embeddings_server() -> MockServer {
    let server = MockServer::start().await;
    for (text, vector) in [("east", json!([1.0, 0.0])), ("north", json!([0.0, 1.0])), ("northeast", json!([1.0, 1.0])), ("west", json!([-1.0, 0.0]))] {
        Mock::given(method("POST"))
            .and(path("/v1/embeddings"))
            .and(body_partial_json(json!({ "input": [text] })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": vector }] })))
            .mount(&server)
            .await;
    }
    server
}

fn runtime_with(server: &MockServer, traces: Option<&std::path::Path>) -> corvid_runtime::Runtime {
    let mut builder = corvid_runtime::Runtime::builder();
    if let Some(dir) = traces {
        builder = builder.trace_to(dir);
    }
    let runtime = builder.build();
    let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 2, Arc::new(embedder));
    runtime
}

/// `north` is nearest `north` (1), then `northeast` (0.707...), with
/// `east` (0) cut by `take(2)`. Within `food`, `northeast` comes first
/// and `west` scores 0. No row has a `later` embedding yet, so a search
/// by it finds nothing.
const EXPECTED: &str = "north=1.0 northeast=0.7071067811865475 | northeast=0.7071067811865475 west=0.0 | ";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rows_are_ranked_by_closeness_and_a_replay_ranks_them_alike() {
    for database in TestDatabase::every_engine().await {
    let source = program(&database.settings());
    database.create_tables(&source).await;
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = embeddings_server().await;
    let traces = tempfile::tempdir().unwrap();
    let runtime = runtime_with(&server, Some(traces.path()));
    let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("searches");
    assert_eq!(answer, Value::String(EXPECTED.into()), "on {}", database.label());
    // A page receives each result as `{item, score}`, the row without its
    // vector, as the application contract describes it.
    let found = run_ir_with_runtime(&ir, Some("closest"), vec![Value::String("north".into())], &runtime_with(&server, None)).await.expect("searches");
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let returned = &ir.agents.iter().find(|agent| agent.name == "closest").unwrap().return_ty;
    let sent = corvid_vm::encode_public_json(&found, returned, &types).expect("a search result is sent");
    assert_eq!(sent, json!([{ "item": { "id": "north", "revision": 1, "topic": "maps" }, "score": 1.0 }, { "item": { "id": "northeast", "revision": 1, "topic": "food" }, "score": 0.7071067811865475 }]));
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let calls = server.received_requests().await.unwrap().len();

    database.remove().await;
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, Some("main"), vec![], &replay).await.expect("replays");
    assert_eq!(replayed, answer, "a replay ranks the same rows");
    assert_eq!(server.received_requests().await.unwrap().len(), calls, "the replay asked no provider");
    database.finish().await;
    }
}

/// Hybrid search (AI breadth B5): a keyword condition and a ranking by
/// meaning in one query, run by the database on both engines. Of the rows
/// whose id holds `east`, the one nearest `north` comes first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_keyword_condition_and_a_ranking_by_meaning_run_as_one_query() {
    for database in TestDatabase::every_engine().await {
    let source = program(&database.settings()).replace(
        "agent main() -> String:",
        "agent hybrid(word: String, question: String) -> String:\n    a = remember(\"east\", \"maps\", \"east\")\n    b = remember(\"north\", \"maps\", \"north\")\n    c = remember(\"northeast\", \"food\", \"northeast\")\n    d = remember(\"west\", \"food\", \"west\")\n    return described(Passage.where(fn (p) -> p.id.contains(word)).nearest(fn (p) -> p.meaning, text_small.embed(question)).take(5))\n\nagent unused() -> String:",
    );
    database.create_tables(&source).await;
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = embeddings_server().await;
    let answer = run_ir_with_runtime(&ir, Some("hybrid"), vec![Value::String("east".into()), Value::String("north".into())], &runtime_with(&server, None))
        .await
        .expect("searches");
    assert_eq!(answer, Value::String("northeast=0.7071067811865475 east=0.0 ".into()), "on {}", database.label());
    database.finish().await;
    }
}

/// Equal scores keep key order, so the ranking is the same on every run.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn equal_scores_keep_key_order() {
    for database in TestDatabase::every_engine().await {
    let source = program(&database.settings()).replace(
        "agent main() -> String:",
        "agent ties() -> String:\n    b = remember(\"b\", \"x\", \"east\")\n    a = remember(\"a\", \"x\", \"east\")\n    c = remember(\"c\", \"x\", \"east\")\n    return described(Passage.nearest(fn (p) -> p.meaning, text_small.embed(\"east\")))\n\nagent unused() -> String:",
    );
    database.create_tables(&source).await;
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = embeddings_server().await;
    let answer = run_ir_with_runtime(&ir, Some("ties"), vec![], &runtime_with(&server, None)).await.expect("searches");
    assert_eq!(answer, Value::String("a=1.0 b=1.0 c=1.0 ".into()), "on {}", database.label());
    database.finish().await;
    }
}

fn errors(decls: &str) -> Vec<String> {
    let source = format!(
        "{MODELS}database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\ntable Passage:\n    key id: String\n    text: String\n    meaning: Embedding<text_small>\n\n{decls}\nagent main() -> Int:\n    return 1\n"
    );
    match compile_to_ir(&source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn a_search_is_checked() {
    for (decls, expected) in [
        (
            "agent f(q: String) -> List<Ranked<Passage>>:\n    return Passage.nearest(fn (p) -> p.meaning, other.embed(q))\n",
            "`Embedding<text_small>`",
        ),
        ("agent f(q: String) -> List<Ranked<Passage>>:\n    return Passage.nearest(fn (p) -> p.text, text_small.embed(q))\n", "`text` is a `String`"),
        ("agent f(q: String) -> Int:\n    return Passage.nearest(fn (p) -> p.meaning, text_small.embed(q)).count()\n", "changes nothing"),
        ("agent f(q: String) -> List<Passage>:\n    return Passage.nearest(fn (p) -> p.meaning, text_small.embed(q))\n", "Ranked<Passage>"),
    ] {
        let found = errors(decls);
        assert!(found.iter().any(|e| e.contains(expected)), "{decls}: {found:#?}");
    }
    let ok = "agent f(q: String) -> List<Ranked<Passage>>:\n    return Passage.all().nearest(fn (p) -> p.meaning, text_small.embed(q)).take(3)\n";
    assert_eq!(errors(ok), Vec::<String>::new());
}

/// `@budget` charges the `embed` call a search's vector comes from.
#[test]
fn a_budget_is_charged_the_query_embedding() {
    let found = errors(
        "@budget($0.00001)\nagent f(q: String) -> List<Ranked<Passage>>:\n    return Passage.nearest(fn (p) -> p.meaning, text_small.embed(q))\n",
    );
    assert!(found.iter().any(|e| e.starts_with("[E0250]")), "{found:#?}");
}

/// A live view of a table with an embedding column is allowed: its rows are
/// sent without the vector, by the encoder routes use. A live ranking by
/// closeness is not built yet, so a live `nearest` is refused by name.
#[test]
fn a_live_view_sends_rows_without_vectors_and_refuses_a_live_search() {
    let live = |query: &str| errors(&format!("traces: none\n\nserver api:\n    live \"/passages\" -> Passage requires anyone:\n        return {query}\n"));
    assert_eq!(live("Passage.all()"), Vec::<String>::new(), "a live view of an embedding table");
    let ranked = live("Passage.nearest(fn (p) -> p.meaning, text_small.embed(\"north\"))");
    assert!(ranked.iter().any(|e| e.contains("uses `nearest`")), "{ranked:#?}");
}

/// `searched approximately` (embeddings E3b-3): on PostgreSQL the migration
/// builds pgvector's HNSW index with cosine distance, and `nearest` searches
/// through it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_approximate_column_gets_an_hnsw_index_on_postgres() {
    for database in TestDatabase::every_engine().await {
        let TestDatabase::Postgres { client, .. } = &database else {
            database.finish().await;
            continue;
        };
        let source = program(&database.settings()).replace(
            "    meaning: Embedding<text_small>\n",
            "    meaning: Embedding<text_small> searched approximately\n",
        );
        database.create_tables(&source).await;
        let index: String = client
            .query_one("SELECT indexdef FROM pg_indexes WHERE schemaname = current_schema() AND indexname = 'Passage_near_meaning'", &[])
            .await
            .expect("the approximate index exists")
            .get(0);
        assert!(index.contains("USING hnsw") && index.contains("vector_cosine_ops"), "{index}");
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server().await;
        let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime_with(&server, None)).await.expect("searches");
        let Value::String(text) = &answer else { panic!("{answer:?}") };
        assert!(text.starts_with("north=1.0 "), "the closest row is found through the index: {text}");
        database.finish().await;
    }
}

#[test]
fn approximate_search_needs_an_embedding_column_on_postgres() {
    let sqlite = errors("").into_iter().count();
    assert_eq!(sqlite, 0);
    let on = |engine: &str, field: &str| {
        let database = match engine {
            "postgres" => "database notes:\n    engine: postgres\n    location: env(\"DATABASE_URL\")\n    tls: required\n    connections: 4\n\n",
            _ => "database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\n",
        };
        let source = format!("{MODELS}{database}table Chunk:\n    key id: String\n{field}\n\nagent main() -> Int:\n    return 1\n");
        match compile_to_ir(&source) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect::<Vec<_>>(),
        }
    };
    assert_eq!(on("postgres", "    meaning: Embedding<text_small> searched approximately"), Vec::<String>::new());
    let sqlite = on("sqlite", "    meaning: Embedding<text_small> searched approximately");
    assert!(sqlite.iter().any(|e| e.starts_with("[E0257]") && e.contains("SQLite does not")), "{sqlite:#?}");
    let text = on("postgres", "    text: String searched approximately");
    assert!(text.iter().any(|e| e.starts_with("[E0257]") && e.contains("is for an embedding column")), "{text:#?}");
}

/// The database ranks on SQLite too, reading only the best rows, so the
/// model check moves into the ranking: a search whose model is not the one
/// the stored vectors came from is refused by name, on both engines, even
/// though it reads no row.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_search_with_another_model_is_refused_without_reading_a_row() {
    for database in TestDatabase::every_engine().await {
        let source = program(&database.settings());
        database.create_tables(&source).await;
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server().await;
        run_ir_with_runtime(&ir, Some("remember"), vec![Value::String("north".into()), Value::String("maps".into()), Value::String("north".into())], &runtime_with(&server, None))
            .await
            .expect("stores");
        // The same declared name, pointed at another provider model.
        let other = corvid_runtime::Runtime::builder().build();
        let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-large").with_base_url(server.uri());
        other.set_embedder("text_small", "openai", "text-embedding-3-large", 2, Arc::new(embedder));
        let error = run_ir_with_runtime(&ir, Some("closest"), vec![Value::String("north".into())], &other)
            .await
            .expect_err("another model's vectors are not comparable")
            .to_string();
        assert!(error.contains("another model"), "on {}: {error}", database.label());
        database.finish().await;
    }
}
