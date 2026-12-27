//! Embeddings E5: a sentence-transformers folder imports as an embedding
//! model. `Embedding<minilm>` is as long as the folder says, `minilm.embed`
//! runs in-process, and its vectors are stored, searched with `nearest`,
//! traced and replayed as a hosted model's are, with the folder's identity.
//! With the local reranker, a program embeds, searches and reranks with no
//! provider at all. Runs on SQLite and, when `CORVID_TEST_POSTGRES_URL` is
//! set, on PostgreSQL. The models are tiny ones written in the test.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_models::testing::{TinyCrossEncoder, TinySentenceEncoder};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use corvid_vm::Value;
use std::path::{Path, PathBuf};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const HEADER: &str = "import model \"models/minilm\" as minilm effects: local_inference\n\
                      import model \"models/reranker\" as ranker effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.001\n\n";

fn program(settings: &str) -> String {
    format!(
        "{HEADER}database notes:\n{settings}\n\n\
         table Passage:\n    key id: String\n    text: String\n    meaning: Embedding<minilm>\n\n\
         agent remember(id: String, text: String) -> String:\n    return match Passage.insert(Passage(id, text, minilm.embed(text))):\n        Ok(p) -> p.id\n        Err(_) -> \"taken\"\n\n\
         agent closest(question: String) -> String:\n    out = \"\"\n    for r in Passage.nearest(fn (p) -> p.meaning, minilm.embed(question)).take(3):\n        out = out + r.item.id + \" \"\n    return out\n\n\
         agent reranked(question: String) -> String:\n    found = Passage.nearest(fn (p) -> p.meaning, minilm.embed(question)).take(3)\n    out = \"\"\n    for r in ranker.rerank(question, found, fn (p) -> p.text):\n        out = out + r.item.id + \" \"\n    return out\n\n\
         agent main() -> String:\n    a = remember(\"river\", \"the river runs north\")\n    b = remember(\"sea\", \"the sea\")\n    c = remember(\"road\", \"the road climbs into the hills\")\n    return closest(\"river\") + \"| \" + reranked(\"river\")\n"
    )
}

fn project(main: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    TinySentenceEncoder::default().write(&dir.path().join("models/minilm"));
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

/// `river` [1,0]; `the river runs north` points between river and north;
/// `the sea` [0,1]; the road points away. Nearest `river` first: the river
/// passage, then the sea, then the road. The reranker's word weights put
/// the river first and the sea before the road too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_local_model_embeds_stores_searches_and_replays_with_no_provider() {
    for database in TestDatabase::every_engine().await {
        let (dir, path) = project("");
        let source = program(&database.settings());
        std::fs::write(&path, &source).unwrap();
        database.create_tables_at(&source, &path).await;
        let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
        let answer = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.unwrap_or_else(|e| panic!("on {}: {e}", database.label()));
        assert_eq!(answer, Value::String("river sea road | river sea road ".into()), "on {}", database.label());
        let trace = runtime.tracer().path().to_path_buf();
        drop(runtime);

        // Traced as an embedding call under the folder's identity.
        let events = read_events_from_path(&trace).unwrap();
        let identity = events.iter().find_map(|event| match event {
            TraceEvent::ModelCall { model, sha256, backend, .. } if model == "minilm.embed" => Some((sha256.clone(), backend.clone())),
            _ => None,
        });
        let (identity, backend) = identity.expect("the call is traced as `minilm.embed`");
        assert_eq!(Some(identity.clone()), corvid_runtime::embedding_column::ir_embedding_identity(&ir, "minilm"), "one identity");
        assert!(backend.is_some_and(|backend| backend.starts_with("local:")));

        // A replay answers without the database and without running a model.
        database.remove().await;
        let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
        let replayed = run_ir_with_runtime(&ir, Some("main"), vec![], &replay).await.expect("replays");
        assert_eq!(replayed, answer, "on {}", database.label());
        database.finish().await;
    }
}

/// The same files give the same identity, so vectors stored on one machine
/// search on another; changed files are another model.
#[test]
fn the_identity_is_the_folders() {
    let (_a, path_a) = project("");
    let (b, path_b) = project("");
    let source = program("    engine: sqlite\n    location: \"notes.sqlite\"");
    let ir_a = compile_to_ir_with_config_at_path(&source, &path_a, None).unwrap();
    let ir_b = compile_to_ir_with_config_at_path(&source, &path_b, None).unwrap();
    let identity = |ir| corvid_runtime::embedding_column::ir_embedding_identity(ir, "minilm").unwrap();
    assert_eq!(identity(&ir_a), identity(&ir_b), "the same files on two machines");
    TinySentenceEncoder { normalize: false, ..TinySentenceEncoder::default() }.write(&b.path().join("models/minilm"));
    let ir_changed = compile_to_ir_with_config_at_path(&source, &path_b, None).unwrap();
    assert_ne!(identity(&ir_a), identity(&ir_changed), "a changed folder is another model");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_text_too_long_for_the_model_is_refused_by_name() {
    let main = format!("{HEADER}agent long() -> Embedding<minilm>:\n    return minilm.embed(\"river river river river river river river river river river river river river river river river river river river river\")\n");
    let (_dir, path) = project(&main);
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let error = run_ir_with_runtime(&ir, Some("long"), vec![], &corvid_runtime::Runtime::builder().build()).await.expect_err("too long");
    assert!(format!("{error}").contains("the model reads at most 16") && format!("{error}").contains("text.chunks"), "{error}");
}

#[test]
fn an_embedding_model_is_typed_and_checked() {
    let (_dir, path) = project("");
    for (body, expected) in [
        ("agent f() -> Embedding<ranker>:\n    return ranker.embed(\"x\")\n", "not a declared `model` or an imported embedding model"),
        ("agent f() -> Int:\n    v = minilm.rerank(\"x\")\n    return 1\n", "an embedding model has no `rerank`; it has `embed(text)`"),
        ("agent f() -> Int:\n    v = minilm(\"x\")\n    return 1\n", "an embedding model is used through `minilm.embed(text)`"),
        ("agent f() -> Embedding<minilm>:\n    return minilm.embed(42)\n", "the text `minilm.embed` embeds"),
    ] {
        let main = format!("{HEADER}{body}");
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.contains(expected)), "{body}\n{found:#?}");
    }
    let over = format!("{HEADER}@budget($0.0005)\nagent f() -> Embedding<minilm>:\n    return minilm.embed(\"river\")\n");
    assert!(errors(&over, &path).iter().any(|e| e.contains("budget") && e.contains("minilm")), "@budget charges the import's effects: {:#?}", errors(&over, &path));
}

/// A local model folder a module imports is typed by the folder's identity
/// where the module's signature is read too: the same folder imported in
/// the main file under another name makes vectors of the same type, and
/// another folder's are refused, naming both.
#[test]
fn a_folder_imported_in_a_module_keeps_its_identity_in_the_file_that_imports_it() {
    let dir = tempfile::tempdir().unwrap();
    TinySentenceEncoder::default().write(&dir.path().join("models/minilm"));
    TinySentenceEncoder { max_seq_length: 8, ..TinySentenceEncoder::default() }.write(&dir.path().join("models/other"));
    std::fs::write(
        dir.path().join("storage.cor"),
        "import model \"models/minilm\" as minilm effects: local_inference\n\n\
         effect local_inference:\n    cost: $0.001\n\n\
         public agent meaning_of(text: String) -> Embedding<minilm>:\n    return minilm.embed(text)\n",
    )
    .unwrap();
    let path = dir.path().join("main.cor");
    let main_with = |folder: &str| {
        format!(
            "import \"./storage\" use meaning_of\n\
             import model \"models/{folder}\" as encoder effects: local_inference\n\n\
             effect local_inference:\n    cost: $0.001\n\n\
             agent keep(text: String) -> Embedding<encoder>:\n    return meaning_of(text)\n"
        )
    };

    let same = main_with("minilm");
    std::fs::write(&path, &same).unwrap();
    assert_eq!(errors(&same, &path), Vec::<String>::new(), "the same folder under another name is the same model");

    let other = main_with("other");
    std::fs::write(&path, &other).unwrap();
    let found = errors(&other, &path);
    assert!(
        found.iter().any(|e| e.contains("Embedding<encoder>") && e.contains("Embedding<minilm>")),
        "another folder's vectors are refused, naming both: {found:#?}"
    );
}

/// Native local models NL-3b: a native build embeds with the local model
/// folder the program imports, placed beside the binary, and its vectors,
/// their values and `==` are the interpreter's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_native_build_embeds_with_a_local_model() {
    let main = "import model \"models/minilm\" as minilm effects: local_inference\n\n\
                effect local_inference:\n    cost: $0.001\n\n\
                agent main() -> String:\n    river = minilm.embed(\"the river runs north\")\n    \
                return river.values().to_json() + \"|\" + (minilm.embed(\"sea\") == minilm.embed(\"sea\")).to_string() + \"|\" + (river == minilm.embed(\"sea\")).to_string()\n";
    let (_dir, path) = project(main);
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    let Value::String(interpreted) = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs") else { panic!("text") };

    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let binary = built.output_path.expect("a binary");
    assert!(binary.parent().unwrap().join("models").join("minilm").is_dir(), "the model folder is placed beside the binary");
    let output = std::process::Command::new(&binary).output().expect("runs");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), &*interpreted);
    assert!(interpreted.ends_with("|true|false"), "{interpreted}");
}

/// An embedding model whose vector is not finite gave an unusable reply, as
/// a local ONNX model's non-finite answer is: `try ... else` runs the
/// fallback, and a finite vector is unchanged. Native builds refuse
/// `try ... else` by name for now; a built program that embeds the same
/// text stops with the interpreter's sentence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_vector_that_is_not_finite_is_caught_by_try() {
    let header = "import model \"models/minilm\" as minilm effects: local_inference\n\n\
                  effect local_inference:\n    cost: $0.001\n\n\
                  agent embeds(text: String) -> String:\n    v = minilm.embed(text)\n    return \"embedded\"\n\n";
    let caught = format!("{header}agent main() -> String:\n    return try embeds(\"the sea\") else \"fallback\"\n");
    let dir = tempfile::tempdir().unwrap();
    TinySentenceEncoder { infinite_word: Some("sea"), ..TinySentenceEncoder::default() }.write(&dir.path().join("models/minilm"));
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &caught).unwrap();
    let ir = compile_to_ir_with_config_at_path(&caught, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let answer = run_ir_with_runtime(&ir, None, vec![], &corvid_runtime::Runtime::builder().build()).await.expect("the fallback runs");
    assert_eq!(answer, Value::String("fallback".into()));
    let finite = format!("{header}agent main() -> String:\n    return try embeds(\"the river\") else \"fallback\"\n");
    std::fs::write(&path, &finite).unwrap();
    let ir = compile_to_ir_with_config_at_path(&finite, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let answer = run_ir_with_runtime(&ir, None, vec![], &corvid_runtime::Runtime::builder().build()).await.expect("embeds");
    assert_eq!(answer, Value::String("embedded".into()), "a finite vector is unchanged");

    // Without `try`, both engines stop with the same sentence.
    let bare = format!("{header}agent main() -> String:\n    return embeds(\"the sea\")\n");
    std::fs::write(&path, &bare).unwrap();
    let ir = compile_to_ir_with_config_at_path(&bare, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let stopped = run_ir_with_runtime(&ir, None, vec![], &corvid_runtime::Runtime::builder().build()).await.expect_err("stops");
    let sentence = "a vector for text 1 with a value that is not a finite number, which no Float can hold";
    assert!(stopped.to_string().contains(sentence), "{stopped}");
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).output().expect("runs");
    assert!(!output.status.success(), "the built program stops");
    assert!(String::from_utf8_lossy(&output.stderr).contains(sentence), "stderr={}", String::from_utf8_lossy(&output.stderr));
}
