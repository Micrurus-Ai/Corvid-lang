//! `Ranked<T>` (embeddings E2): one result of a search or a reranker, its
//! `item` and its `score`. A program reads both, returns results from
//! routes and actions, and hands them to a prompt. A score is measured,
//! never claimed: no program constructs one, none is read from JSON, and
//! none is a prompt's result, a table column or a store field. A page, an
//! SDK and an assistant all see the same `{item, score}`.

use corvid_driver::compile_to_ir_with_config_at_path;

const NOTE: &str = "public type Note:\n    text: String\n\n";

fn errors(main: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    match compile_to_ir_with_config_at_path(main, &file, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

fn with_main(decls: &str) -> String {
    format!("{NOTE}{decls}\nagent main() -> Int:\n    return 1\n")
}

#[test]
fn a_result_has_its_item_and_its_score() {
    let main = with_main(
        "agent strong(found: List<Ranked<Note>>) -> List<String>:\n    texts: List<String> = []\n    for r in found:\n        if r.score >= 0.8:\n            texts = texts + [r.item.text]\n    return texts\n",
    );
    assert_eq!(errors(&main), Vec::<String>::new());

    let main = with_main("agent f(r: Ranked<Note>) -> String:\n    return r.text\n");
    let found = errors(&main);
    assert!(found.iter().any(|e| e.contains("no field named `text` on type `Ranked<Note>`")), "the item's fields are on `item`: {found:#?}");

    let main = with_main("agent f(r: Ranked<Note>) -> String:\n    return r.score\n");
    let found = errors(&main);
    assert!(found.iter().any(|e| e.contains("Float")), "a score is a Float: {found:#?}");
}

/// Results of one item type are not results of another.
#[test]
fn ranked_results_are_typed_by_their_item() {
    let main = with_main("public type Other:\n    text: String\n\nagent f(r: Ranked<Note>) -> Ranked<Other>:\n    return r\n");
    let found = errors(&main);
    assert!(found.iter().any(|e| e.starts_with("[E0207]") && e.contains("`Ranked<Other>`") && e.contains("`Ranked<Note>`")), "{found:#?}");
}

/// A program cannot make a score up.
#[test]
fn no_program_constructs_a_score() {
    let main = with_main("agent f(n: Note) -> Int:\n    r = Ranked(n, 0.99)\n    return 1\n");
    assert!(!errors(&main).is_empty(), "`Ranked` is not a constructor");

    let main = with_main(
        "public type Results:\n    found: List<Ranked<Note>>\n\nagent f(text: String) -> Results:\n    return Results.from_json(text).unwrap()\n",
    );
    let found = errors(&main);
    assert!(found.iter().any(|e| e.contains("a `Ranked` result is produced by a search or a reranker, not read from JSON")), "{found:#?}");

    let main = with_main("agent f(r: Ranked<Note>) -> String:\n    return r.to_json()\n");
    assert_eq!(errors(&main), Vec::<String>::new(), "a result is sent as JSON");
}

#[test]
fn a_score_is_never_claimed_or_stored() {
    for (decls, place) in [
        ("prompt rank(q: String) -> List<Ranked<Note>>:\n    \"Rank notes for {q}\"\n", "a prompt's result"),
        ("table Kept:\n    key id: String\n    best: Ranked<Note>\n", "a table column"),
        ("session Last:\n    best: Option<Ranked<Note>>\n", "a store field"),
    ] {
        let found = errors(&with_main(decls));
        assert!(
            found.iter().any(|e| e.starts_with("[E0252]") && e.contains(&format!("`Ranked` cannot be {place}"))),
            "{place}: {found:#?}"
        );
    }
    let main = with_main("prompt answer(q: String, found: List<Ranked<Note>>) -> String:\n    \"Answer {q} from {found}\"\n");
    assert_eq!(errors(&main), Vec::<String>::new(), "a prompt may answer from results");
}

/// The contract names the type, and every client writes it as the one
/// record `{item, score}`.
#[test]
fn every_client_sees_one_item_and_score() {
    let main = format!(
        "{NOTE}public type Results:\n    found: List<Ranked<Note>>\n\npublic agent search(q: String) -> Results:\n    return Results([])\n\nagent main() -> Int:\n    return 1\n"
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, &main).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(&main, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let results = contract.types.iter().find(|ty| ty.name == "Results").expect("Results is public");
    assert_eq!(results.fields[0].type_name, "List<Ranked<Note>>");

    let types = corvid_abi::ts_client::emit_ts_client(&contract)
        .expect("the TypeScript client writes it")
        .into_iter()
        .find(|file| file.filename == "types.ts")
        .unwrap()
        .contents;
    assert!(types.contains("found: Array<{ item: Note; score: number }>"), "{types}");

    let openapi = corvid_abi::openapi::emit_openapi(&contract).to_string();
    assert!(openapi.contains(r#""required":["item","score"]"#), "{openapi}");

    for (language, expected) in [
        (corvid_abi::sdk_gen::SdkLanguage::Python, "found: list[Ranked[Note]]"),
        (corvid_abi::sdk_gen::SdkLanguage::Swift, "CorvidRanked<Note>"),
        (corvid_abi::sdk_gen::SdkLanguage::Kotlin, "CorvidRanked<Note>"),
    ] {
        let sdk: String = corvid_abi::sdk_gen::emit_sdk(&contract, language)
            .unwrap_or_else(|e| panic!("{language:?}: {e}"))
            .into_iter()
            .map(|file| file.contents)
            .collect();
        assert!(sdk.contains(expected), "{language:?}: {sdk}");
    }
}

/// Searches run on the interpreter, as tables do, so a native build
/// refuses a result by name.
#[test]
fn a_native_build_refuses_a_result_by_name() {
    let main = with_main("agent f(found: List<Ranked<Note>>) -> Int:\n    return 1\n");
    let ir = {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.cor");
        std::fs::write(&file, &main).unwrap();
        compile_to_ir_with_config_at_path(&main, &file, None).unwrap_or_else(|d| panic!("{d:#?}"))
    };
    assert!(ir.agents.iter().any(|agent| agent.name == "f"));
    assert!(!corvid_codegen_cl::is_native_value_type_for(
        &corvid_types::Type::Ranked(Box::new(corvid_types::Type::Int)),
        corvid_codegen_cl::NativeTypeQuestion::Lowering
    ));
}
