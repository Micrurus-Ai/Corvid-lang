//! `Embedding<model>` (embeddings E1c): a vector typed by the model that made
//! it. Two models' embeddings never mix, even of one dimension, because
//! their numbers mean different things; an embedding has no public JSON
//! form and stays out of the application contract.

use corvid_driver::compile_to_ir_with_config_at_path;

const MODELS: &str = "effect embedding_call:\n    cost: $0.00002\n\n\
                      model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 1536\n    effects: embedding_call\n\n\
                      model other:\n    provider: openai\n    name: \"text-embedding-3-large\"\n    embeds: 1536\n\n\
                      public type Passage:\n    text: String\n    meaning: Embedding<text_small>\n\n";

fn errors(main: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    match compile_to_ir_with_config_at_path(main, &file, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn an_embedding_is_typed_by_its_model() {
    let main = format!("{MODELS}agent keep(p: Passage) -> Embedding<text_small>:\n    return p.meaning\n\nagent main() -> Int:\n    return 1\n");
    assert_eq!(errors(&main), Vec::<String>::new());
}

/// `other` gives vectors of the same length, which mean something else.
#[test]
fn another_models_embedding_is_another_type() {
    let main = format!("{MODELS}agent wrong(p: Passage) -> Embedding<other>:\n    return p.meaning\n\nagent main() -> Int:\n    return 1\n");
    let found = errors(&main);
    assert!(found.iter().any(|e| e.contains("Embedding<other>") && e.contains("Embedding<text_small>")), "{found:#?}");
}

#[test]
fn an_embedding_names_a_declared_embedding_model() {
    for (ty, expected) in [
        ("Embedding<Passage>", "`Passage` is not a declared `model`"),
        ("Embedding<chat>", "does not say `embeds: N`"),
        ("Embedding<text_small, other>", "its one argument is the name of a declared model"),
    ] {
        let main = format!("{MODELS}model chat:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\nagent f(x: {ty}) -> Int:\n    return 1\n\nagent main() -> Int:\n    return 1\n");
        let found = errors(&main);
        assert!(found.iter().any(|e| e.starts_with("[E0249]") && e.contains(expected)), "{ty}: {found:#?}");
    }
}

#[test]
fn a_models_dimension_and_effects_are_checked() {
    for (field, expected) in [("embeds: 0", "out of range"), ("effects: nowhere", "names an effect the program declares")] {
        let main = format!("model m:\n    provider: openai\n    name: \"x\"\n    {field}\n\nagent main() -> Int:\n    return 1\n");
        let found = errors(&main);
        assert!(found.iter().any(|e| e.starts_with("[E0904]") && e.contains(expected)), "{field}: {found:#?}");
    }
}

/// The vectors stay on the server: `to_json()` refuses one, and the
/// contract lists `Passage` without its `meaning`.
#[test]
fn an_embedding_has_no_public_form() {
    let main = format!("{MODELS}agent send(p: Passage) -> String:\n    return p.to_json()\n\nagent main() -> Int:\n    return 1\n");
    let found = errors(&main);
    assert!(found.iter().any(|e| e.contains("an `Embedding` has no JSON form")), "{found:#?}");

    let main = format!("{MODELS}agent main() -> Int:\n    return 1\n");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, &main).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(&main, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let passage = contract.types.iter().find(|ty| ty.name == "Passage").expect("Passage is public");
    let names: Vec<&str> = passage.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["text"], "the embedding never leaves the server");
}
