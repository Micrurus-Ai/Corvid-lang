//! Retired declarations RD-1: `@retired("why, and what to use instead")`
//! on a tool, prompt, agent or action keeps it working and makes each call a
//! warning, `W0210`, naming it and the reason, in this file and through an
//! import. A retired declaration calling another is not warned, so a library
//! retires a family at once. `std/rag`'s index tools are retired in favour of
//! typed tables.

use corvid_driver::{analyze_with_config_at_path, compile_to_ir};
use std::path::Path;

fn retired_warnings(source: &str, path: &Path) -> Vec<String> {
    let result = analyze_with_config_at_path(source, path, None);
    assert!(result.ok(), "a retired declaration still compiles: {:#?}", result.diagnostics);
    result.warnings.into_iter().filter(|w| w.code == "W0210").map(|w| w.message).collect()
}

fn in_dir(main: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    (dir, path)
}

#[test]
fn each_call_to_a_retired_declaration_is_warned_with_its_reason() {
    let main = "@retired(\"call `lookup` instead, which reads the cache\")\n\
                tool fetch(id: String) -> String\n\n\
                tool lookup(id: String) -> String\n\n\
                @retired(\"call `summarize` instead\")\n\
                prompt brief(text: String) -> String:\n    \"Brief {text}\"\n\n\
                @retired(\"call `move_card`, which also checks the column's limit\")\n\
                action move(card: Int) -> Int requires anyone:\n    return card\n\n\
                agent main() -> Int:\n    a = fetch(\"1\")\n    b = fetch(\"2\")\n    c = brief(a)\n    d = lookup(\"3\")\n    return move(1)\n";
    let (_dir, path) = in_dir(main, &[]);
    let warnings = retired_warnings(main, &path);
    assert_eq!(
        warnings,
        vec![
            "`fetch` is retired: call `lookup` instead, which reads the cache",
            "`fetch` is retired: call `lookup` instead, which reads the cache",
            "`brief` is retired: call `summarize` instead",
            "`move` is retired: call `move_card`, which also checks the column's limit",
        ],
        "one warning per call, and none for `lookup`"
    );
    // It still runs: retired is a warning, never an error.
    assert!(compile_to_ir(main).is_ok());
}

#[test]
fn a_retired_declaration_calling_another_is_not_warned() {
    let main = "@retired(\"use `fresh`\")\ntool old(id: String) -> String\n\n\
                @retired(\"use `fresh_family`\")\nagent old_family(id: String) -> String:\n    return old(id)\n\n\
                agent main() -> String:\n    return old_family(\"1\")\n";
    let (_dir, path) = in_dir(main, &[]);
    assert_eq!(retired_warnings(main, &path), vec!["`old_family` is retired: use `fresh_family`"]);
}

#[test]
fn a_call_through_an_import_is_warned() {
    let library = "@retired(\"call `search_v2` instead\")\npublic tool search(q: String) -> String\n\npublic tool search_v2(q: String) -> String\n";
    let used = "import \"./library\" use search, search_v2\n\nagent main() -> String:\n    return search(\"q\") + search_v2(\"q\")\n";
    let (_dir, path) = in_dir(used, &[("library.cor", library)]);
    assert_eq!(retired_warnings(used, &path), vec!["`search` is retired: call `search_v2` instead"]);
    let qualified = "import \"./library\" as lib\n\nagent main() -> String:\n    return lib.search(\"q\")\n";
    let (_dir, path) = in_dir(qualified, &[("library.cor", library)]);
    assert_eq!(retired_warnings(qualified, &path), vec!["`search` is retired: call `search_v2` instead"]);
}

#[test]
fn the_old_index_tools_are_retired_in_favour_of_typed_tables() {
    let main = "import \"std:rag\" use rag_search, rag_ingest\n\n\
                agent main() -> Int:\n    n = rag_ingest(\"index\", \"doc\", \"source\", \"text\", 200)\n    found = rag_search(\"index\", \"q\", 3)\n    return 1\n";
    let (_dir, path) = in_dir(main, &[]);
    let warnings = retired_warnings(main, &path);
    assert_eq!(warnings.len(), 2, "{warnings:#?}");
    assert!(warnings[0].starts_with("`rag_ingest` is retired: store each piece in a typed table instead"), "{warnings:#?}");
    assert!(warnings[1].starts_with("`rag_search` is retired: search a typed table instead: `Chunk.nearest("), "{warnings:#?}");
}

#[test]
fn a_retirement_says_why() {
    for (source, expected) in [
        ("@retired()\ntool t(x: String) -> String\n\nagent main() -> Int:\n    return 1\n", "the reason, as `@retired(\"use X instead\")`"),
        ("@retired(\"\")\ntool t(x: String) -> String\n\nagent main() -> Int:\n    return 1\n", "the reason"),
        ("@retired(\"a\")\n@retired(\"b\")\ntool t(x: String) -> String\n\nagent main() -> Int:\n    return 1\n", "at most one `@retired"),
        ("@budget($1.00)\ntool t(x: String) -> String\n\nagent main() -> Int:\n    return 1\n", "only `@retired(\"…\")` before a `tool` or a `prompt`"),
    ] {
        let found = match compile_to_ir(source) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
        };
        assert!(found.iter().any(|e| e.contains(expected)), "{source}\n{found:#?}");
    }
    // `retired` stays an ordinary name.
    assert!(compile_to_ir("agent main(retired: Int) -> Int:\n    return retired\n").is_ok());
}

/// RD-2: a retired action's reason reaches the contract and the TypeScript
/// client's `@deprecated` from its one declaration. (The description an
/// assistant is offered appends the same contract field.)
#[test]
fn a_retired_actions_reason_reaches_the_contract_and_the_client() {
    let source = "@retired(\"call `move_card`, which also checks the column's limit */ really\")\n\
                  action move(card: Int) -> Int requires anyone:\n    return card\n\n\
                  action move_card(card: Int) -> Int requires anyone:\n    return card\n";
    let contract = corvid_driver::compile_to_application_contract_with_config(source, "main.cor", "test", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let reason = |name: &str| contract.actions.iter().find(|a| a.callable.name == name).and_then(|a| a.retired.clone());
    assert_eq!(reason("move").as_deref(), Some("call `move_card`, which also checks the column's limit */ really"));
    assert_eq!(reason("move_card"), None, "only the retired action says so");
    let json = serde_json::to_value(&contract).unwrap();
    let actions = json["actions"].as_array().unwrap();
    assert!(actions.iter().any(|a| a["retired"].is_string()));
    assert!(actions.iter().filter(|a| a["name"] == "move_card").all(|a| a.get("retired").is_none()), "absent, not null");

    let client = corvid_abi::ts_client::emit_ts_client(&contract).unwrap().into_iter().map(|f| f.contents).collect::<String>();
    assert!(client.contains("@deprecated call `move_card`, which also checks the column's limit *\\/ really"), "{client}");
    let undeprecated = client.split("move_card(").next().unwrap().matches("@deprecated").count();
    assert_eq!(undeprecated, 1, "one action is deprecated");
}
