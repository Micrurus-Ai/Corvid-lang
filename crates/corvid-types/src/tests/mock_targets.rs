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
        hint.contains("a mock replaces a tool or a prompt, declared in this file or in a module it imports, and names it the way a call does"),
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

// `mock ai.lookup(...)`: a member of a module imported whole, named the
// way a call to it is. One case for each refusal, the accepted case, and
// the record lowering reads.

const AI: &str = "public tool lookup(id: String) -> String\n\npublic prompt summarize(text: String) -> String:\n    \"\"\"Summarize {text}\"\"\"\n\ntool hidden(id: String) -> String\n\npublic agent describe(id: String) -> String:\n    return lookup(id)\n";

fn check_against_ai(src: &str) -> crate::Checked {
    let modules = super::module_resolution_from_source("./ai", "ai", AI, &[]);
    super::check_with_modules(src, &modules)
}

fn coded(checked: &crate::Checked) -> Vec<(String, String)> {
    checked.errors.iter().map(|e| (e.kind.code().to_string(), e.kind.message())).collect()
}

#[test]
fn a_tool_and_a_prompt_of_a_module_imported_whole_are_mocked() {
    let checked = check_against_ai(
        "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n\nmock ai.summarize(text: String) -> String:\n    return text\n",
    );
    assert!(checked.errors.is_empty(), "{:#?}", coded(&checked));
}

/// The mock stands in for the declaration in the module: the checker
/// records it where lowering reads it, as for a call `ai.lookup(...)`.
#[test]
fn a_mock_through_a_module_records_the_declaration_it_replaces() {
    let src = "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return id\n";
    let checked = check_against_ai(src);
    assert!(checked.errors.is_empty(), "{:#?}", coded(&checked));
    let at = src.find("lookup(").unwrap();
    let target = checked
        .imported_calls
        .iter()
        .find(|(span, _)| span.start == at)
        .map(|(_, target)| target)
        .expect("the mock's target is recorded at the member's name");
    assert_eq!(target.name, "lookup");
    assert!(matches!(target.kind, crate::ImportedCallKind::Tool), "{target:?}");
}

#[test]
fn an_agent_of_a_module_is_refused_with_what_it_is() {
    let checked = check_against_ai("import \"./ai\" as ai\n\nmock ai.describe(id: String) -> String:\n    return \"x\"\n");
    assert_eq!(
        coded(&checked),
        [(
            "E0916".to_string(),
            "a mock cannot replace `ai.describe`: it is an agent of the module imported as `ai`, not a tool or a prompt; a test runs an agent as written, so mock the tools and prompts it calls".to_string()
        )]
    );
}

/// A member the module does not make `public` is refused as a call
/// `ai.hidden(...)` is.
#[test]
fn a_member_that_is_not_public_is_refused_as_a_call_is() {
    let checked = check_against_ai("import \"./ai\" as ai\n\nmock ai.hidden(id: String) -> String:\n    return id\n");
    assert_eq!(coded(&checked).len(), 1, "{:#?}", coded(&checked));
    assert_eq!(checked.errors[0].kind.code(), "E0305");
    assert!(matches!(&checked.errors[0].kind, TypeErrorKind::ImportedDeclIsPrivate { alias, name } if alias == "ai" && name == "hidden"));
}

#[test]
fn a_member_the_module_does_not_have_is_refused_as_a_call_is() {
    let checked = check_against_ai("import \"./ai\" as ai\n\nmock ai.fetch(id: String) -> String:\n    return id\n");
    assert_eq!(coded(&checked).len(), 1, "{:#?}", coded(&checked));
    assert!(matches!(&checked.errors[0].kind, TypeErrorKind::UnknownImportMember { alias, name } if alias == "ai" && name == "fetch"));
}

/// A first part that names nothing is an import the file lacks: only an
/// import can stand there. It is reported once, by the checker, with the
/// import to add; the resolver does not also call it an undefined name.
#[test]
fn an_alias_that_names_no_import_is_reported_once() {
    let src = "import \"./ai\" as ai\n\nmock search.lookup(id: String) -> String:\n    return id\n";
    let tokens = corvid_syntax::lex(src).unwrap();
    let (file, perr) = corvid_syntax::parse_file(&tokens);
    assert!(perr.is_empty(), "{perr:?}");
    let resolved = corvid_resolve::resolve(&file);
    assert!(resolved.errors.is_empty(), "{:?}", resolved.errors);
    let checked = check_against_ai(src);
    assert_eq!(coded(&checked).len(), 1, "{:#?}", coded(&checked));
    assert!(matches!(&checked.errors[0].kind, TypeErrorKind::UnknownImportAlias { alias } if alias == "search"));
}

/// A first part that is a name of the file but not an import is refused
/// as an unknown import alias.
#[test]
fn a_first_part_that_is_not_an_import_is_refused() {
    let checked = check_against_ai(
        "import \"./ai\" as ai\n\ntool search(id: String) -> String\n\nmock search.lookup(id: String) -> String:\n    return id\n",
    );
    assert_eq!(coded(&checked).len(), 1, "{:#?}", coded(&checked));
    assert!(matches!(&checked.errors[0].kind, TypeErrorKind::UnknownImportAlias { alias } if alias == "search"));
}

/// The mock is held to the member's signature, read in the module that
/// declares it.
#[test]
fn a_mock_through_a_module_is_held_to_the_members_signature() {
    let checked = check_against_ai("import \"./ai\" as ai\n\nmock ai.lookup(id: Int) -> String:\n    return \"x\"\n");
    assert_eq!(coded(&checked).len(), 1, "{:#?}", coded(&checked));
    assert!(
        matches!(&checked.errors[0].kind, TypeErrorKind::TypeMismatch { expected, got, context } if expected == "String" && got == "Int" && context == "mock `ai.lookup` parameter `id`"),
        "{:#?}",
        coded(&checked)
    );
    let checked = check_against_ai("import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> Int:\n    return 1\n");
    assert!(
        checked.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { context, .. } if context == "mock `ai.lookup` return type")),
        "{:#?}",
        coded(&checked)
    );
    let checked = check_against_ai("import \"./ai\" as ai\n\nmock ai.lookup(id: String, extra: String) -> String:\n    return id\n");
    assert!(
        checked.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::ArityMismatch { callee, expected: 1, got: 2 } if callee == "mock ai.lookup")),
        "{:#?}",
        coded(&checked)
    );
}
