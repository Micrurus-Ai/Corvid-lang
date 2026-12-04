//! Embeddings E4c-1: a table that holds retrieved knowledge says so,
//! `table Chunk grounded:`, and each result of a `nearest` search of it is
//! `Grounded<Ranked<Chunk>>`, with the row as its source, named by the
//! table and its key. A page receives `{value, sources}` around each
//! `{item, score}`, and a prompt that answers from the results can be
//! required to cite them. A table without the word is unchanged, and its
//! results cannot be cited. Runs on SQLite and, when
//! `CORVID_TEST_POSTGRES_URL` is set, on PostgreSQL.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::MockAdapter;
use corvid_vm::Value;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const MODELS: &str = "effect embedding_call:\n    cost: $0.00002\n\n\
                      model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 2\n    effects: embedding_call\n\n";

fn program(settings: &str) -> String {
    format!(
        r#"{MODELS}database notes:
{settings}

table Chunk grounded:
    key id: String
    source: String
    text: String
    meaning: Embedding<text_small>

agent remember(id: String, source: String, text: String) -> String:
    return match Chunk.insert(Chunk(id, source, text, text_small.embed(text))):
        Ok(c) -> c.id
        Err(_) -> "taken"

agent closest(question: String) -> List<Grounded<Ranked<Chunk>>>:
    return Chunk.nearest(fn (c) -> c.meaning, text_small.embed(question)).take(2)

prompt answer(question: String, found: List<Grounded<Ranked<Chunk>>>) -> Grounded<String>:
    cites found strictly
    "Answer {{question}} from {{found}}"

agent ask(question: String) -> Grounded<String>:
    a = remember("north", "atlas", "the river runs north to the sea")
    b = remember("east", "atlas", "the road climbs east into the hills")
    return answer(question, closest(question))
"#
    )
}

async fn embeddings_server() -> MockServer {
    let server = MockServer::start().await;
    for (text, vector) in [
        ("the river runs north to the sea", json!([0.0, 1.0])),
        ("the road climbs east into the hills", json!([1.0, 0.0])),
        ("where does the river go", json!([0.1, 1.0])),
    ] {
        Mock::given(method("POST"))
            .and(path("/v1/embeddings"))
            .and(body_partial_json(json!({ "input": [text] })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": vector }] })))
            .mount(&server)
            .await;
    }
    server
}

fn runtime_answering(server: &MockServer, reply: &str) -> corvid_runtime::Runtime {
    let runtime = corvid_runtime::Runtime::builder()
        .llm(Arc::new(MockAdapter::new("mock-1").reply("answer", json!(reply)).reply("answer_from", json!(reply)).reply("answer_rows", json!(reply))))
        .default_model("mock-1")
        .build();
    let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 2, Arc::new(embedder));
    runtime
}

/// The sources a page is sent for each result, without their timestamps.
fn sent_sources(sent: &serde_json::Value) -> Vec<Vec<(String, String)>> {
    sent.as_array()
        .expect("a list")
        .iter()
        .map(|result| {
            result["sources"]
                .as_array()
                .expect("sources")
                .iter()
                .map(|s| (s["kind"].as_str().unwrap().to_string(), s["name"].as_str().unwrap().to_string()))
                .collect()
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_result_of_a_grounded_search_names_its_row_and_can_be_cited() {
    for database in TestDatabase::every_engine().await {
        let source = program(&database.settings());
        database.create_tables(&source).await;
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server().await;

        // An answer quoting the nearest passage cites it, and carries the
        // row it came from as its source.
        let runtime = runtime_answering(&server, "It says the river runs north to the sea.");
        let answer = run_ir_with_runtime(&ir, Some("ask"), vec![Value::String("where does the river go".into())], &runtime)
            .await
            .unwrap_or_else(|e| panic!("on {}: {e}", database.label()));
        let Value::Grounded(grounded) = &answer else { panic!("on {}: a grounded answer, got {answer:?}", database.label()) };
        assert!(grounded.provenance.has_source("Chunk[\"north\"]"), "on {}: {:?}", database.label(), grounded.provenance);

        // A page receives each result as `{value, sources}` around
        // `{item, score}`, with the row's table and key as its source and
        // the vector left out.
        let found = run_ir_with_runtime(&ir, Some("closest"), vec![Value::String("where does the river go".into())], &runtime)
            .await
            .expect("searches");
        let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        let returned = &ir.agents.iter().find(|agent| agent.name == "closest").unwrap().return_ty;
        let sent = corvid_vm::encode_public_json(&found, returned, &types).expect("a grounded search result is sent");
        assert_eq!(
            sent_sources(&sent),
            vec![
                vec![("retrieval".to_string(), "Chunk[\"north\"]".to_string())],
                vec![("retrieval".to_string(), "Chunk[\"east\"]".to_string())],
            ],
            "on {}",
            database.label()
        );
        assert_eq!(
            sent[0]["value"]["item"],
            json!({ "id": "north", "revision": 1, "source": "atlas", "text": "the river runs north to the sea" }),
            "on {}",
            database.label()
        );
        assert!(sent[0]["value"]["score"].as_f64().unwrap() > 0.99);
        database.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_that_quotes_no_result_is_refused() {
    for database in TestDatabase::every_engine().await {
        let source = program(&database.settings());
        database.create_tables(&source).await;
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server().await;
        let runtime = runtime_answering(&server, "It flows into a lake far to the south.");
        let error = run_ir_with_runtime(&ir, Some("ask"), vec![Value::String("where does the river go".into())], &runtime)
            .await
            .expect_err("an answer citing nothing it was given");
        assert!(format!("{error}").contains("citation verification failed"), "on {}: {error}", database.label());
        database.finish().await;
    }
}

/// Grounded reads GR-1: a field read from a grounded result keeps the
/// result's sources, so the text of each found row can be cited strictly
/// on its own, and an answer that quotes none of it is refused.
const FIELD_READS: &str = r#"
agent passages(question: String) -> List<Grounded<String>>:
    a = remember("north", "atlas", "the river runs north to the sea")
    b = remember("east", "atlas", "the road climbs east into the hills")
    texts: List<Grounded<String>> = []
    for result in closest(question):
        texts.append(result.item.text)
    return texts

prompt answer_from(question: String, passages: List<Grounded<String>>) -> Grounded<String>:
    cites passages strictly
    "Answer {question} from {passages}"

agent ask_from_text(question: String) -> Grounded<String>:
    return answer_from(question, passages(question))
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_field_read_from_a_grounded_result_keeps_its_row_as_source() {
    for database in TestDatabase::every_engine().await {
        let source = format!("{}{FIELD_READS}", program(&database.settings()));
        database.create_tables(&source).await;
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server().await;
        let runtime = runtime_answering(&server, "It says the river runs north to the sea.");
        let question = || vec![Value::String("where does the river go".into())];

        let texts = run_ir_with_runtime(&ir, Some("passages"), question(), &runtime).await.expect("reads");
        let Value::List(texts) = texts else { panic!("a list") };
        let sources: Vec<bool> = texts
            .iter_cloned()
            .into_iter()
            .zip(["Chunk[\"north\"]", "Chunk[\"east\"]"])
            .map(|(text, row)| matches!(&text, Value::Grounded(g) if g.provenance.has_source(row)))
            .collect();
        assert_eq!(sources, vec![true, true], "on {}: each text keeps its row as source", database.label());

        let answer = run_ir_with_runtime(&ir, Some("ask_from_text"), question(), &runtime)
            .await
            .unwrap_or_else(|e| panic!("on {}: {e}", database.label()));
        let Value::Grounded(grounded) = &answer else { panic!("on {}: a grounded answer, got {answer:?}", database.label()) };
        assert!(grounded.provenance.has_source("Chunk[\"north\"]"), "on {}: {:?}", database.label(), grounded.provenance);

        let unfounded = runtime_answering(&server, "It flows into a lake far to the south.");
        let error = run_ir_with_runtime(&ir, Some("ask_from_text"), question(), &unfounded)
            .await
            .expect_err("an answer citing none of the texts");
        assert!(format!("{error}").contains("citation verification failed"), "on {}: {error}", database.label());
        database.finish().await;
    }
}

/// Grounded reads GR-2: a keyword lookup of a grounded table carries its
/// rows as sources, so it can be cited strictly; a search by meaning and a
/// keyword lookup together keep the sources of both halves; and the rows a
/// maintenance loop reads can be saved and deleted as before.
const KEYWORD_READS: &str = r#"
agent by_keyword(word: String) -> List<Grounded<Chunk>>:
    return Chunk.where(fn (c) -> c.source == word).take(10)

prompt answer_rows(question: String, found: List<Grounded<Chunk>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} from {found}"

agent ask_keyword(question: String, word: String) -> Grounded<String>:
    a = remember("north", "atlas", "the river runs north to the sea")
    b = remember("east", "gazetteer", "the road climbs east into the hills")
    return answer_rows(question, by_keyword(word))

agent ask_hybrid(question: String, word: String) -> Grounded<String>:
    a = remember("north", "atlas", "the river runs north to the sea")
    b = remember("east", "gazetteer", "the road climbs east into the hills")
    texts: List<Grounded<String>> = []
    for result in Chunk.nearest(fn (c) -> c.meaning, text_small.embed(question)).take(1):
        texts.append(result.item.text)
    for row in by_keyword(word):
        texts.append(row.text)
    return answer_from(question, texts)

agent one(id: String) -> Option<Grounded<Chunk>>:
    return Chunk.get(id)

agent resource(old: String, new: String) -> Int:
    changed = 0
    for c in Chunk.where(fn (c) -> c.source == old):
        saved = match Chunk.save(Chunk { source: new, ..c }):
            Ok(row) -> 1
            Err(_) -> 0
        changed = changed + saved
    return changed

agent forget(word: String) -> Int:
    gone = 0
    for c in by_keyword(word):
        removed = match Chunk.delete(c):
            Ok(row) -> 1
            Err(_) -> 0
        gone = gone + removed
    return gone

agent how_many() -> Int:
    return Chunk.all().count()

agent shouted(word: String) -> List<Grounded<String>>:
    a = remember("north", "atlas", "the river runs north to the sea")
    b = remember("east", "gazetteer", "the road climbs east into the hills")
    out: List<Grounded<String>> = []
    for row in Chunk.all():
        if row.text.contains(word):
            out.append(row.text.to_upper().replace("ROAD", "PATH"))
    return out

agent labels(word: String) -> List<Grounded<String>>:
    out: List<Grounded<String>> = []
    for row in Chunk.all():
        label = match row.text.contains(word):
            true -> row.source
            false -> row.id
        out.append(label)
    return out

agent texts_by_pattern() -> List<Grounded<String>>:
    out: List<Grounded<String>> = []
    for row in Chunk.all():
        text = match row:
            Chunk { text, .. } -> text
        out.append(text)
    return out

agent lengths() -> List<Grounded<Int>>:
    out: List<Grounded<Int>> = []
    for row in Chunk.all():
        out.append(row.text.length())
    return out
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_keyword_lookup_of_a_grounded_table_carries_its_rows_as_sources() {
    for database in TestDatabase::every_engine().await {
        let source = format!("{}{FIELD_READS}{KEYWORD_READS}", program(&database.settings()));
        database.create_tables(&source).await;
        let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server().await;
        let on = database.label();
        let text = |value: &str| Value::String(value.into());
        let source_of = |answer: &Value, row: &str| matches!(answer, Value::Grounded(g) if g.provenance.has_source(row));

        // Grounded methods GM-1: a builtin method on a grounded field
        // gives a grounded result with the same row as its source, and a
        // grounded `Bool` decides a condition.
        let shouted = run_ir_with_runtime(&ir, Some("shouted"), vec![text("road")], &runtime_answering(&server, "unused"))
            .await
            .unwrap_or_else(|e| panic!("on {on}: {e}"));
        let Value::List(shouted) = shouted else { panic!("on {on}: a list") };
        let shouted = shouted.iter_cloned();
        assert_eq!(shouted.len(), 1, "on {on}: only the row whose text holds the word");
        let Value::Grounded(upper) = &shouted[0] else { panic!("on {on}: grounded, got {:?}", shouted[0]) };
        assert!(matches!(upper.inner.get(), Value::String(s) if &*s == "THE PATH CLIMBS EAST INTO THE HILLS"), "on {on}: {:?}", upper.inner.get());
        assert!(upper.provenance.has_source("Chunk[\"east\"]") && !upper.provenance.has_source("Chunk[\"north\"]"), "on {on}: {:?}", upper.provenance);
        let lengths = run_ir_with_runtime(&ir, Some("lengths"), vec![], &runtime_answering(&server, "unused")).await.expect("reads");
        let Value::List(lengths) = lengths else { panic!("on {on}: a list") };
        assert!(
            lengths.iter_cloned().iter().all(|n| matches!(n, Value::Grounded(g) if matches!(g.inner.get(), Value::Int(_)))),
            "on {on}: each length is a grounded number"
        );

        // Grounded methods GM-3: a literal pattern decides on a grounded
        // `Bool`, and a name a record pattern binds out of a grounded row
        // is grounded by that row.
        let strings = |value: Value| -> Vec<(String, bool, bool)> {
            let Value::List(items) = value else { panic!("on {on}: a list") };
            items
                .iter_cloned()
                .into_iter()
                .map(|item| match item {
                    Value::Grounded(g) => match g.inner.get() {
                        Value::String(s) => (s.to_string(), g.provenance.has_source("Chunk[\"east\"]"), g.provenance.has_source("Chunk[\"north\"]")),
                        other => panic!("on {on}: a string, got {other:?}"),
                    },
                    other => panic!("on {on}: grounded, got {other:?}"),
                })
                .collect()
        };
        let labels = run_ir_with_runtime(&ir, Some("labels"), vec![text("road")], &runtime_answering(&server, "unused")).await.expect("matches");
        let mut labels = strings(labels);
        labels.sort();
        assert_eq!(labels, vec![("gazetteer".to_string(), true, false), ("north".to_string(), false, true)], "on {on}");
        let by_pattern = run_ir_with_runtime(&ir, Some("texts_by_pattern"), vec![], &runtime_answering(&server, "unused")).await.expect("matches");
        let mut by_pattern = strings(by_pattern);
        by_pattern.sort();
        assert_eq!(
            by_pattern,
            vec![
                ("the river runs north to the sea".to_string(), false, true),
                ("the road climbs east into the hills".to_string(), true, false),
            ],
            "on {on}: each bound text names its own row"
        );

        // A keyword lookup is cited strictly, and the answer names its row.
        let runtime = runtime_answering(&server, "It says the road climbs east into the hills.");
        let answer = run_ir_with_runtime(&ir, Some("ask_keyword"), vec![text("where does the road go"), text("gazetteer")], &runtime)
            .await
            .unwrap_or_else(|e| panic!("on {on}: {e}"));
        assert!(source_of(&answer, "Chunk[\"east\"]"), "on {on}: {answer:?}");
        assert!(!source_of(&answer, "Chunk[\"north\"]"), "on {on}: only the row the lookup kept: {answer:?}");

        // An answer that quotes no kept row is refused.
        let unfounded = runtime_answering(&server, "It flows into a lake far to the south.");
        let error = run_ir_with_runtime(&ir, Some("ask_keyword"), vec![text("where does the road go"), text("gazetteer")], &unfounded)
            .await
            .expect_err("an answer citing no kept row");
        assert!(format!("{error}").contains("citation verification failed"), "on {on}: {error}");

        // Hybrid: the nearest passage and the keyword's row both reach the
        // answer as sources.
        let hybrid = run_ir_with_runtime(&ir, Some("ask_hybrid"), vec![text("where does the river go"), text("gazetteer")], &runtime)
            .await
            .unwrap_or_else(|e| panic!("on {on}: {e}"));
        assert!(source_of(&hybrid, "Chunk[\"north\"]") && source_of(&hybrid, "Chunk[\"east\"]"), "on {on}: both halves' sources: {hybrid:?}");

        // A page receives a grounded read as `{value, sources}`.
        let one = run_ir_with_runtime(&ir, Some("one"), vec![text("east")], &runtime).await.expect("reads");
        let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        let returned = &ir.agents.iter().find(|agent| agent.name == "one").unwrap().return_ty;
        let sent = corvid_vm::encode_public_json(&one, returned, &types).expect("a grounded row is sent");
        assert_eq!(sent["value"]["text"], "the road climbs east into the hills", "on {on}: {sent}");
        assert_eq!(sent["sources"][0]["name"], "Chunk[\"east\"]", "on {on}: {sent}");

        // Maintenance reads the same grounded rows and writes them back.
        let run_int = |agent: &'static str, args: Vec<Value>| {
            let (ir, runtime) = (&ir, &runtime);
            async move {
                match run_ir_with_runtime(ir, Some(agent), args, runtime).await.unwrap_or_else(|e| panic!("{agent}: {e}")) {
                    Value::Int(n) => n,
                    other => panic!("{agent}: an Int, got {other:?}"),
                }
            }
        };
        assert_eq!(run_int("resource", vec![text("gazetteer"), text("almanac")]).await, 1, "on {on}: saved from a spread");
        assert_eq!(run_int("forget", vec![text("almanac")]).await, 1, "on {on}: a grounded row is deleted");
        assert_eq!(run_int("how_many", vec![]).await, 1, "on {on}: a count is a plain number");
        database.finish().await;
    }
}

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

fn declared(table_head: &str, body: &str) -> String {
    format!(
        "{MODELS}database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\n{table_head}\n    key id: String\n    text: String\n    meaning: Embedding<text_small>\n\n{body}\nagent main() -> Int:\n    return 1\n"
    )
}

#[test]
fn a_grounded_search_is_typed_and_only_a_grounded_table_can_be_cited() {
    let search = "agent f(q: String) -> List<Grounded<Ranked<Chunk>>>:\n    return Chunk.nearest(fn (c) -> c.meaning, text_small.embed(q))\n";
    assert_eq!(errors(&declared("table Chunk grounded:", search)), Vec::<String>::new());
    assert_eq!(errors(&declared("table Chunk grounded in notes:", search)), Vec::<String>::new(), "with the database named");

    // A grounded result may be used as a plain one, leaving its sources
    // behind, as any `Grounded<T>` may be used as a `T`; only claiming
    // sources is checked.
    let plain = "agent f(q: String) -> List<Ranked<Chunk>>:\n    return Chunk.nearest(fn (c) -> c.meaning, text_small.embed(q))\n";
    assert_eq!(errors(&declared("table Chunk grounded:", plain)), Vec::<String>::new());

    // Results typed as grounded from a table that is not are refused.
    let claimed = errors(&declared("table Chunk:", search));
    assert!(claimed.iter().any(|e| e.contains("Grounded<Ranked<Chunk>>")), "{claimed:#?}");

    // A table without the word is not a source: its results cannot be cited.
    let cited = "prompt answer(found: List<Ranked<Chunk>>) -> Grounded<String>:\n    cites found strictly\n    \"Answer from {found}\"\n";
    let found = errors(&declared("table Chunk:", cited));
    assert!(found.iter().any(|e| e.contains("found")), "{found:#?}");

    // A `where` read of a grounded table may be used as plain rows too,
    // leaving its sources behind, as any grounded value may.
    let read = "agent f() -> List<Chunk>:\n    return Chunk.where(fn (c) -> c.text == \"x\")\n";
    assert_eq!(errors(&declared("table Chunk grounded:", read)), Vec::<String>::new());
}

/// Grounded reads GR-2: every read of a grounded table that returns rows is
/// grounded; a count or a list of keys quotes no row and stays plain; a
/// table without the word is unchanged.
#[test]
fn every_read_of_a_grounded_table_is_typed_grounded() {
    let reads = "agent kept(word: String) -> List<Grounded<Chunk>>:
    return Chunk.where(fn (c) -> c.text == word).take(5)

agent every() -> List<Grounded<Chunk>>:
    return Chunk.all()

agent one(id: String) -> Option<Grounded<Chunk>>:
    return Chunk.get(id)

agent keyed() -> Map<String, Grounded<Chunk>>:
    return Chunk.all().by_key()

agent how_many() -> Int:
    return Chunk.all().count()

agent names() -> List<String>:
    return Chunk.all().keys()

agent text_or(id: String, fallback: Grounded<String>) -> Grounded<String>:
    return match Chunk.get(id):
        Some(c) -> c.text
        None -> fallback
";
    assert_eq!(errors(&declared("table Chunk grounded:", reads)), Vec::<String>::new());

    // The same reads of a table that is not grounded are not sources.
    for claimed in [
        "agent f() -> List<Grounded<Chunk>>:\n    return Chunk.all()\n",
        "agent f(id: String) -> Option<Grounded<Chunk>>:\n    return Chunk.get(id)\n",
    ] {
        let found = errors(&declared("table Chunk:", claimed));
        assert!(found.iter().any(|e| e.contains("Grounded<Chunk>")), "{claimed}: {found:#?}");
    }
}

/// GR-2: code that maintains a grounded table compiles as it did before its
/// reads were grounded: fields read, rows saved from a spread, rows deleted,
/// and a `get` matched. A strict agent may write a grounded row back, since
/// the row is its own source, but may not drop a field's sources silently.
#[test]
fn maintaining_a_grounded_table_compiles_unchanged() {
    let maintenance = "agent retitle(old: String, new: String) -> Int:
    changed = 0
    for c in Chunk.where(fn (c) -> c.text == old):
        saved = match Chunk.save(Chunk { text: new, ..c }):
            Ok(row) -> 1
            Err(_) -> 0
        changed = changed + saved
    return changed

agent forget(word: String) -> Int:
    gone = 0
    for c in Chunk.where(fn (c) -> c.text == word):
        removed = match Chunk.delete(c):
            Ok(row) -> 1
            Err(_) -> 0
        gone = gone + removed
    return gone

agent text_of(id: String) -> String:
    return match Chunk.get(id):
        Some(c) -> c.text
        None -> \"\"

@grounded_pure
agent drop_one(id: String) -> Bool:
    return match Chunk.get(id):
        Some(c) -> match Chunk.delete(c):
            Ok(row) -> true
            Err(_) -> false
        None -> false
";
    assert_eq!(errors(&declared("table Chunk grounded:", maintenance)), Vec::<String>::new());

    let leak = "@grounded_pure
agent leak(id: String) -> String:
    return match Chunk.get(id):
        Some(c) -> c.text
        None -> \"\"
";
    let found = errors(&declared("table Chunk grounded:", leak));
    assert!(found.iter().any(|e| e.contains("grounded_pure")), "a strict agent keeps the sources: {found:#?}");
}

/// GR-2: every read of a grounded table is grounded, so a table of
/// retrieved knowledge looked up by keyword alone needs no embedding column.
/// (Before, only `nearest` grounded, and such a table was refused, `E0258`.)
#[test]
fn a_grounded_table_needs_no_embedding_column() {
    let source = format!(
        "{MODELS}database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\ntable Note grounded:\n    key id: String\n    text: String\n\nagent about(word: String) -> List<Grounded<Note>>:\n    return Note.where(fn (n) -> n.text == word)\n\nagent main() -> Int:\n    return 1\n"
    );
    assert_eq!(errors(&source), Vec::<String>::new());
}

#[test]
fn grounded_stays_an_ordinary_name_elsewhere() {
    let source = declared(
        "table Chunk:",
        "agent f(grounded: Int) -> Int:\n    return grounded + 1\n",
    );
    assert_eq!(errors(&source), Vec::<String>::new());
}
