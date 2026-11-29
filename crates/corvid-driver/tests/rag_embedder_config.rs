//! A declared `[rag]` embedder is used or refused by name; only a
//! configuration that declares none searches lexically.

use corvid_driver::load_rag_embedder;

fn project(toml: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), toml).unwrap();
    let main = dir.path().join("src").join("main.cor");
    std::fs::write(&main, "agent main() -> Int:\n    return 1\n").unwrap();
    (dir, main)
}

#[test]
fn no_declared_embedder_searches_lexically() {
    let (_dir, main) = project("[package]\nname = \"notes\"\n");
    assert!(load_rag_embedder(&main).unwrap().is_none());
}

#[test]
fn a_misspelled_embedder_is_refused_by_name_not_searched_lexically() {
    let (_dir, main) = project("[rag]\nembedder = \"opneai\"\n");
    let error = load_rag_embedder(&main).err().expect("refused");
    assert!(error.contains("`[rag] embedder = \"opneai\"` is not an embedder"), "{error}");
    assert!(error.contains("`\"openai\"`, `\"ollama\"`"), "{error}");
}

#[test]
fn a_declared_ollama_embedder_needs_no_key() {
    let (_dir, main) = project("[rag]\nembedder = \"ollama\"\n");
    assert!(load_rag_embedder(&main).unwrap().is_some());
}
