//! Embeddings E2b and E3a: an `Embedding<m>` table column on SQLite and,
//! when `CORVID_TEST_POSTGRES_URL` is set, on PostgreSQL. The vector is
//! stored with the identity of the model that made it, read back exactly,
//! and refused by name when another model made it or its length is not
//! the model's `embeds: N`. Its declared type carries the dimension. A
//! table holds an embedding only as a column of its own.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const MODEL: &str = "effect embedding_call:\n    cost: $0.00002\n\n\
                     model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 3\n    effects: embedding_call\n\n";

fn program(settings: &str) -> String {
    format!(
        r#"{MODEL}database notes:
{settings}

table Passage:
    key id: String
    text: String
    meaning: Embedding<text_small>
    draft: Option<Embedding<text_small>>

agent remember(id: String, text: String) -> String:
    return match Passage.insert(Passage(id, text, text_small.embed(text), None)):
        Ok(p) -> p.id
        Err(_) -> "taken"

agent recall(id: String) -> List<Float>:
    return match Passage.get(id):
        Some(p) -> p.meaning.values()
        None -> []

agent has_draft(id: String) -> Bool:
    return match Passage.get(id):
        Some(p) -> p.draft != None
        None -> false

agent main() -> String:
    return remember("a", "milk")
"#
    )
}

async fn embeddings_server(vector: serde_json::Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "data": [{ "index": 0, "embedding": vector }] })),
        )
        .mount(&server)
        .await;
    server
}

fn runtime_with(server: &MockServer, model_id: &str) -> corvid_runtime::Runtime {
    let runtime = corvid_runtime::Runtime::builder().build();
    let embedder =
        corvid_runtime::rag::OpenAiEmbedder::new("sk-test", model_id).with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", model_id, 3, Arc::new(embedder));
    runtime
}

/// The `meaning` column's declared type and its stored bytes for row `a`.
async fn stored_column(database: &TestDatabase) -> (String, Vec<u8>) {
    match database {
        TestDatabase::Sqlite { path, .. } => {
            let connection = rusqlite::Connection::open(path).unwrap();
            let declared = connection
                .query_row(
                    "SELECT type FROM pragma_table_info('Passage') WHERE name = 'meaning'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let bytes = connection
                .query_row("SELECT meaning FROM Passage WHERE id = 'a'", [], |row| {
                    row.get(0)
                })
                .unwrap();
            (declared, bytes)
        }
        TestDatabase::Postgres { client, .. } => {
            let declared: String = client
                .query_one(
                    "SELECT domain_name FROM information_schema.columns WHERE table_name = 'Passage' AND column_name = 'meaning' AND table_schema = current_schema()",
                    &[],
                )
                .await
                .unwrap()
                .get(0);
            let bytes: Vec<u8> = client
                .query_one("SELECT meaning::bytea FROM \"Passage\" WHERE id = 'a'", &[])
                .await
                .unwrap()
                .get(0);
            (declared, bytes)
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_embedding_is_stored_with_its_model_and_read_back_exactly() {
    for database in TestDatabase::every_engine().await {
        let source = program(&database.settings());
        database.create_tables(&source).await;
        let ir =
            compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server(json!([0.5, -0.25, 1.0])).await;
        let runtime = runtime_with(&server, "text-embedding-3-small");
        let stored = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime)
            .await
            .expect("stores");
        assert_eq!(stored, corvid_vm::Value::String("a".into()));
        let read = run_ir_with_runtime(
            &ir,
            Some("recall"),
            vec![corvid_vm::Value::String("a".into())],
            &runtime,
        )
        .await
        .expect("reads");
        assert_eq!(read.to_string(), "[0.5, -0.25, 1.0]");
        let draft = run_ir_with_runtime(
            &ir,
            Some("has_draft"),
            vec![corvid_vm::Value::String("a".into())],
            &runtime,
        )
        .await
        .expect("reads");
        assert_eq!(
            draft.to_string(),
            "false",
            "an optional embedding not made yet is NULL"
        );

        // The column declares its dimension; the stored value carries the
        // model's identity and then three little-endian floats.
        let (declared, bytes) = stored_column(&database).await;
        let expected = if matches!(database, TestDatabase::Sqlite { .. }) {
            "EMBEDDING BLOB(3)"
        } else {
            "corvid_embedding_3"
        };
        assert_eq!(declared, expected, "on {}", database.label());
        assert_eq!(bytes.len(), 4 + 16 + 3 * 4);
        assert_eq!(&bytes[..4], b"CVE1");
        assert_eq!(&bytes[20..24], &0.5f32.to_le_bytes());
        database.finish().await;
    }
}

/// The same declared name pointed at another provider model reads the
/// stored vectors as another model's, and refuses them by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_vector_another_model_made_is_refused_by_name() {
    for database in TestDatabase::every_engine().await {
        let source = program(&database.settings());
        database.create_tables(&source).await;
        let ir =
            compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
        let server = embeddings_server(json!([0.5, -0.25, 1.0])).await;
        run_ir_with_runtime(
            &ir,
            Some("main"),
            vec![],
            &runtime_with(&server, "text-embedding-3-small"),
        )
        .await
        .expect("stores");
        let changed = runtime_with(&server, "text-embedding-3-large");
        let error = run_ir_with_runtime(
            &ir,
            Some("recall"),
            vec![corvid_vm::Value::String("a".into())],
            &changed,
        )
        .await
        .expect_err("another model's vector is not comparable")
        .to_string();
        assert!(
            error.contains("column `meaning` of table `Passage`")
                && error.contains("made by another model than `text_small`"),
            "{error}"
        );
        database.finish().await;
    }
}

/// On PostgreSQL the database itself refuses bytes that are not a vector
/// Corvid wrote, of the column's length.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn postgres_refuses_bytes_that_are_not_a_vector_of_the_columns_length() {
    for database in TestDatabase::every_engine().await {
        let TestDatabase::Postgres { client, .. } = &database else {
            database.finish().await;
            continue;
        };
        let source = program(&database.settings());
        database.create_tables(&source).await;
        for bytes in [b"CVE1short".to_vec(), vec![0u8; 32]] {
            let refused = client
                .execute("INSERT INTO \"Passage\" (id, text, meaning, revision) VALUES ('x', 't', $1::bytea::corvid_embedding_3, 1)", &[&bytes])
                .await;
            assert!(refused.is_err(), "{bytes:?} must be refused");
        }
        database.finish().await;
    }
}

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics
            .into_iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect(),
    }
}

#[test]
fn an_embedding_is_a_column_of_its_own() {
    let sqlite = "database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\n";
    for (decls, expected) in [
        ("type Holder:\n    meaning: Embedding<text_small>\n\ntable T:\n    key id: Int\n    held: Holder\n", "in field `Holder.meaning` would be stored as JSON"),
        ("table T:\n    key id: Int\n    many: List<Embedding<text_small>>\n", "would be stored as JSON"),
    ] {
        let found = errors(&format!("{MODEL}{sqlite}{decls}\nagent main() -> Int:\n    return 1\n"));
        assert!(found.iter().any(|e| e.starts_with("[E0253]") && e.contains(expected)), "{decls}: {found:#?}");
    }
    let postgres = "database notes:\n    engine: postgres\n    location: env(\"DATABASE_URL\")\n    tls: required\n    connections: 4\n\n";
    let found = errors(&format!("{MODEL}{postgres}table T:\n    key id: Int\n    meaning: Embedding<text_small>\n\nagent main() -> Int:\n    return 1\n"));
    assert_eq!(
        found,
        Vec::<String>::new(),
        "an embedding column on PostgreSQL"
    );

    let found = errors(&format!(
        "{MODEL}{sqlite}table T:\n    key id: Int\n    meaning: Embedding<text_small>\n\nagent q(m: Embedding<text_small>) -> List<T>:\n    return T.where(fn (t) -> t.meaning == m)\n\nagent main() -> Int:\n    return 1\n"
    ));
    assert!(
        found
            .iter()
            .any(|e| e.contains("searched by closeness with `nearest`")),
        "an embedding is not compared: {found:#?}"
    );
}
