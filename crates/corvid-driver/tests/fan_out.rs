//! Dynamic fan-out (B46 FO-1): what the compiler accepts and refuses.

fn diagnostics(source: &str) -> Vec<String> {
    match corvid_driver::compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|d| format!("{} {}", d.code, d.message)).collect(),
    }
}

const TOOLS: &str = "tool summarize(text: String) -> Int\n\n";

#[test]
fn the_value_is_a_list_of_the_bodys_type_in_the_inputs_order() {
    let ok = format!(
        "{TOOLS}agent lengths(docs: List<String>) -> List<Int>:\n    sizes: List<Int> = parallel for doc in docs, at most 8:\n        summarize(doc)\n    return sizes\n"
    );
    assert_eq!(diagnostics(&ok), Vec::<String>::new());
    let wrong = ok.replace("sizes: List<Int>", "sizes: List<String>");
    assert!(!diagnostics(&wrong).is_empty(), "a List<Int> was accepted as a List<String>");
}

#[test]
fn the_limit_is_written_and_from_1_to_256() {
    let with = |limit: &str| {
        format!("{TOOLS}agent all(docs: List<String>) -> List<Int>:\n    return parallel for doc in docs, at most {limit}:\n        summarize(doc)\n")
    };
    for refused in ["0", "257"] {
        let found = diagnostics(&with(refused));
        assert!(found.iter().any(|d| d.starts_with("E0246") && d.contains(refused)), "at most {refused}: {found:?}");
    }
    assert_eq!(diagnostics(&with("256")), Vec::<String>::new());
    let named = format!("{TOOLS}agent all(docs: List<String>, width: String) -> List<Int>:\n    return parallel for doc in docs, at most width:\n        summarize(doc)\n");
    assert!(diagnostics(&named).iter().any(|d| d.starts_with("E0246")), "{:?}", diagnostics(&named));
    // The limit has no default.
    let unstated = format!("{TOOLS}agent all(docs: List<String>) -> List<Int>:\n    return parallel for doc in docs:\n        summarize(doc)\n");
    assert!(diagnostics(&unstated).iter().any(|d| d.contains("at most")), "{:?}", diagnostics(&unstated));
}

#[test]
fn a_fan_out_runs_over_a_list() {
    let source = format!("{TOOLS}agent all(doc: String) -> List<Int>:\n    return parallel for d in doc, at most 2:\n        summarize(d)\n");
    assert!(diagnostics(&source).iter().any(|d| d.starts_with("E0247")), "{:?}", diagnostics(&source));
}

/// Items run at once, so the body is one expression: there is no outer
/// local two items could assign.
#[test]
fn the_body_is_one_expression() {
    let source = format!(
        "{TOOLS}agent all(docs: List<String>) -> List<Int>:\n    return parallel for doc in docs, at most 2:\n        size = summarize(doc)\n        size\n"
    );
    let found = diagnostics(&source);
    assert!(found.iter().any(|d| d.contains("put an item's steps in an agent") || d.contains("one expression")), "{found:?}");
}

#[test]
fn an_atomic_block_cannot_hold_a_fan_out() {
    let source = "\
database notes:
    engine: sqlite
    location: \"notes.sqlite\"

table Note:
    key id: Int
    text: String

tool summarize(text: String) -> Int

agent all(docs: List<String>) -> Int:
    atomic:
        sizes = parallel for doc in docs, at most 2:
            summarize(doc)
    return 0
";
    let found = diagnostics(source);
    assert!(found.iter().any(|d| d.contains("cannot hold a `parallel for`")), "{found:?}");
}

/// A fan-out runs on the interpreter until native fan-out is built, and a
/// native build says so instead of degrading.
#[test]
fn a_native_build_refuses_a_fan_out_by_name() {
    let source = format!("{TOOLS}agent all(docs: List<String>) -> List<Int>:\n    return parallel for doc in docs, at most 2:\n        summarize(doc)\n");
    let ir = corvid_driver::compile_to_ir(&source).expect("compiles");
    let reason = corvid_driver::native_ability(&ir).expect_err("not native");
    assert!(reason.to_string().contains("parallel for"), "{reason}");
}
