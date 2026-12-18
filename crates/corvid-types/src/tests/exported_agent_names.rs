//! An exported agent may not take a name the C library or the runtime
//! already uses (E0270): exported under it, the agent would replace that
//! function in the host's process.

use super::check;
use crate::errors::TypeErrorKind;

fn exported(name: &str) -> String {
    format!(
        "pub extern \"c\"
agent {name}(n: Int) -> Int:
    return n + 1
"
    )
}

fn taken(name: &str) -> Vec<(String, String, String)> {
    check(&exported(name))
        .errors
        .into_iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::ExternCNameTaken { .. }))
        .map(|e| (e.kind.code().to_string(), e.kind.message(), e.kind.hint().unwrap_or_default()))
        .collect()
}

#[test]
fn an_exported_agent_named_for_a_c_library_function_is_refused_by_name() {
    let refused = taken("read");
    assert_eq!(refused.len(), 1, "{refused:?}");
    let (code, message, hint) = &refused[0];
    assert_eq!(code, "E0270");
    assert_eq!(
        message,
        "extern \"c\" agent `read` takes the name of a C library function, and would replace it in every program that loads the library"
    );
    assert!(hint.contains("rename the agent"), "{hint}");
    for name in ["rename", "write", "malloc", "sqrt", "floorf"] {
        assert_eq!(taken(name).len(), 1, "{name}");
    }
}

#[test]
fn an_exported_agent_named_main_or_for_the_runtime_is_refused() {
    let main = taken("main");
    assert!(main[0].1.contains("a program's entry point `main`"), "{main:?}");
    let runtime = taken("corvid_call_agent");
    assert!(runtime[0].1.contains("the runtime's own entry points"), "{runtime:?}");
}

#[test]
fn an_exported_agent_with_its_own_name_and_an_unexported_read_are_accepted() {
    for name in ["read_note", "text_of", "score", "corvidae"] {
        assert!(taken(name).is_empty(), "{name}");
    }
    let unexported = check(
        "agent read(n: Int) -> Int:
    return n + 1
",
    );
    assert!(unexported.errors.is_empty(), "{:?}", unexported.errors);
}
