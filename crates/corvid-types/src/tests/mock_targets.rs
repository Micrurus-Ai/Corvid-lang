//! A `mock` that names something a mock cannot replace says what it named,
//! what that is, and what a mock can replace. It read "cannot call a value
//! of type `mock target describe`", which said none of the three (market
//! readiness, item 10a). One case for each kind of name a mock cannot
//! replace; the tool and the prompt it can replace still compile.

use super::{check, checked_with_file};
use crate::errors::TypeErrorKind;

/// The refusals of `src`: code, message and hint.
fn refusals(src: &str) -> Vec<(String, String, String)> {
    check(src)
        .errors
        .iter()
        .map(|e| (e.kind.code().to_string(), e.kind.message(), e.kind.hint().unwrap_or_default()))
        .collect()
}

/// The one refusal of `src`, which must be the mock's.
fn the_refusal(src: &str) -> (String, String, String) {
    let found = refusals(src);
    assert_eq!(found.len(), 1, "{found:#?}");
    let (code, message, hint) = found.into_iter().next().unwrap();
    assert_eq!(code, "E0916", "{message}");
    assert!(
        hint.contains("a mock replaces a tool or a prompt: one declared in this file, or one imported by name with `use`"),
        "{hint}"
    );
    (code, message, hint)
}

#[test]
fn an_agent_is_refused_with_what_to_mock_instead() {
    let (_, message, _) = the_refusal(
        "tool lookup(id: String) -> String\n\nagent describe(id: String) -> String:\n    return lookup(id)\n\nmock describe(id: String) -> String:\n    return \"x\"\n",
    );
    assert_eq!(
        message,
        "a mock cannot replace `describe`: it is an agent, not a tool or a prompt; a test runs an agent as written, so mock the tools and prompts it calls"
    );
}

#[test]
fn a_calc_is_refused_as_a_function() {
    let (_, message, _) = the_refusal("calc double(n: Int) -> Int:\n    return n * 2\n\nmock double(n: Int) -> Int:\n    return 0\n");
    assert_eq!(message, "a mock cannot replace `double`: it is a function, not a tool or a prompt");
}

#[test]
fn a_type_is_refused() {
    let (_, message, _) = the_refusal("type Order:\n    id: String\n\nmock Order(id: String) -> String:\n    return id\n");
    assert_eq!(message, "a mock cannot replace `Order`: it is a type, not a tool or a prompt");
}

#[test]
fn a_name_built_into_corvid_is_refused() {
    let (_, message, _) = the_refusal("mock ask(question: String) -> String:\n    return \"yes\"\n");
    assert_eq!(message, "a mock cannot replace `ask`: it is built into Corvid");
}

/// A name declared nowhere is the resolver's to report, once; the checker
/// adds no second error about the mock.
#[test]
fn a_name_declared_nowhere_is_reported_once() {
    let src = "mock lookup(id: String) -> String:\n    return id\n";
    let tokens = corvid_syntax::lex(src).unwrap();
    let (file, perr) = corvid_syntax::parse_file(&tokens);
    assert!(perr.is_empty(), "{perr:?}");
    let resolved = corvid_resolve::resolve(&file);
    assert_eq!(resolved.errors.len(), 1, "{:?}", resolved.errors);
    let (_, _, checked) = checked_with_file(src);
    assert!(
        !checked.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::NotAMockTarget { .. } | TypeErrorKind::NotCallable { .. })),
        "{:?}",
        checked.errors
    );
}

#[test]
fn a_tool_and_a_prompt_are_still_mocked() {
    let src = "tool lookup(id: String) -> String\n\nprompt summarize(text: String) -> String:\n    \"\"\"Summarize {text}\"\"\"\n\nmock lookup(id: String) -> String:\n    return id\n\nmock summarize(text: String) -> String:\n    return text\n";
    assert!(refusals(src).is_empty(), "{:#?}", refusals(src));
}
