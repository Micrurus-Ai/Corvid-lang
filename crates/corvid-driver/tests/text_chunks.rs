//! Embeddings E4b: `text.chunks(size)` cuts a text into `TextChunk`s, each
//! with its `text` and its `start` and `end` in characters, exactly as
//! `rag_ingest` cuts a document, through the runtime's one chunker. A
//! program fills its own embedding table with them.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_vm::Value;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const TEXT: &str = "Corvid types every effect. Replay is deterministic. Budgets are checked before the program runs. Every chunk keeps its place.";

async fn run(source: &str, agent: &str) -> Result<Value, String> {
    let ir = compile_to_ir(source).map_err(|errors| format!("{errors:#?}"))?;
    let runtime = corvid_runtime::Runtime::builder().build();
    run_ir_with_runtime(&ir, Some(agent), vec![], &runtime).await.map_err(|e| e.to_string())
}

/// The chunks a program gets are the runtime chunker's, which `rag_ingest`
/// also uses: the same texts and character offsets.
#[tokio::test]
async fn chunks_are_the_windows_rag_ingest_makes() {
    let source = format!(
        "agent main() -> String:\n    out = \"\"\n    for piece in \"{TEXT}\".chunks(40):\n        out = out + piece.start.to_string() + \"-\" + piece.end.to_string() + \":\" + piece.text + \"|\"\n    return out\n"
    );
    let got = run(&source, "main").await.unwrap();
    let expected: String = corvid_runtime::rag::chunk_text(TEXT, 40)
        .unwrap()
        .into_iter()
        .map(|chunk| format!("{}-{}:{}|", chunk.start_char, chunk.end_char, chunk.text))
        .collect();
    assert_eq!(got, Value::String(expected.clone().into()));
    assert!(expected.matches('|').count() >= 3, "the text is cut into several chunks: {expected}");
    // Each chunk's text is the original between its offsets.
    let chars: Vec<char> = TEXT.chars().collect();
    for chunk in corvid_runtime::rag::chunk_text(TEXT, 40).unwrap() {
        assert_eq!(chars[chunk.start_char..chunk.end_char].iter().collect::<String>(), chunk.text);
    }
}

#[tokio::test]
async fn a_size_below_one_is_refused_by_name() {
    let error = run("agent main() -> Int:\n    return \"abc\".chunks(0).length()\n", "main").await.unwrap_err();
    assert!(error.contains("`chunks` needs a chunk size of at least 1 character, got 0"), "{error}");
    let empty = run("agent main() -> Int:\n    return \"\".chunks(10).length()\n", "main").await.unwrap();
    assert_eq!(empty, Value::Int(0), "an empty text has no chunks");
}

#[tokio::test]
async fn a_chunk_is_sent_as_json_and_never_read_from_it() {
    let sent = run("agent main() -> String:\n    return \"One. Two.\".chunks(100)[0].to_json()\n", "main").await.unwrap();
    assert_eq!(sent, Value::String(json!({"end": 9, "start": 0, "text": "One. Two."}).to_string().into()));
    let error = compile_to_ir("type Kept:\n    piece: TextChunk\n\nagent main(text: String) -> Int:\n    k = Kept.from_json(text)\n    return 1\n")
        .unwrap_err()
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(error.contains("a `TextChunk` is produced by `text.chunks(size)`, not read from JSON"), "{error}");
}

#[test]
fn the_contract_declares_a_chunk_and_native_code_holds_it_as_a_record() {
    let main = "public agent pieces(text: String) -> List<TextChunk>:\n    return text.chunks(200)\n\nagent main() -> Int:\n    return 1\n";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(main, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let chunk = contract.types.iter().find(|ty| ty.name == "TextChunk").expect("the contract declares TextChunk");
    let fields: Vec<(&str, &str)> = chunk.fields.iter().map(|f| (f.name.as_str(), f.type_name.as_str())).collect();
    assert_eq!(fields, [("text", "String"), ("start", "Int"), ("end", "Int")]);
    // Native code rewrites a chunk as an ordinary record before the check
    // of what it runs reads the program, so a program that cuts text
    // compiles natively.
    let program = "agent cut(text: String) -> List<TextChunk>:\n    return text.chunks(4)\n";
    let ir = corvid_driver::compile_to_ir(program).unwrap_or_else(|d| panic!("{d:#?}"));
    corvid_driver::native_ability(&ir).expect("a program that cuts text is native");
}

/// The pattern the retrieval reference shows: a document cut into chunks,
/// each embedded into the program's own table and searched by meaning.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_fills_its_own_embedding_table_from_chunks() {
    for database in TestDatabase::every_engine().await {
    let source = format!(
        r##"effect embedding_call:
    cost: $0.00002

model text_small:
    provider: openai
    name: "text-embedding-3-small"
    embeds: 2
    effects: embedding_call

database notes:
{settings}

table Chunk:
    key id: String
    source: String
    text: String
    start: Int
    meaning: Embedding<text_small>

agent remember(source: String, document: String) -> Int:
    added = 0
    for piece in document.chunks(40):
        id = source + "#" + piece.start.to_string()
        added = added + match Chunk.insert(Chunk(id, source, piece.text, piece.start, text_small.embed(piece.text))):
            Ok(_) -> 1
            Err(_) -> 0
    return added

agent main() -> String:
    added = remember("notes", "{TEXT}")
    found = Chunk.nearest(fn (c) -> c.meaning, text_small.embed("replay")).take(2)
    return added.to_string() + " " + found.length().to_string() + " " + found[0].item.source
"##,
        settings = database.settings()
    );
    database.create_tables(&source).await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": [0.6, 0.8] }] })))
        .mount(&server)
        .await;
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 2, Arc::new(embedder));
    let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("runs");
    let chunks = corvid_runtime::rag::chunk_text(TEXT, 40).unwrap().len();
    assert_eq!(answer, Value::String(format!("{chunks} 2 notes").into()), "on {}", database.label());
    database.finish().await;
    }
}
