//! `mock ai.lookup(...)` names a tool or prompt of a module imported whole,
//! written the way a call to it is (market readiness, item 10a). It was
//! refused with E0062 until it was built; the design is
//! `docs/proposals/mocking-a-whole-module-import.md`.

use corvid_ast::Decl;
use corvid_syntax::{lex, parse_file};

fn errors_of(source: &str) -> Vec<String> {
    let tokens = lex(source).expect("the source lexes");
    parse_file(&tokens).1.iter().map(|error| format!("{} {}", error.kind.code(), error.kind)).collect()
}

fn mocks_of(source: &str) -> Vec<(Option<String>, String)> {
    let tokens = lex(source).expect("the source lexes");
    let (file, errors) = parse_file(&tokens);
    assert!(errors.is_empty(), "{errors:#?}");
    file.decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Mock(mock) => Some((mock.module.as_ref().map(|m| m.name.clone()), mock.target.name.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mock_of_a_name_inside_a_whole_module_parses_with_its_module() {
    let source = "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n";
    assert_eq!(mocks_of(source), [(Some("ai".to_string()), "lookup".to_string())]);
    let tokens = lex(source).unwrap();
    let (file, _) = parse_file(&tokens);
    let Decl::Mock(mock) = &file.decls[1] else { panic!("{:#?}", file.decls) };
    assert_eq!(mock.written_target(), "ai.lookup");
    // Each half keeps its own place in the source, so the alias and the
    // member are each found where they are written.
    assert_eq!(&source[mock.module.as_ref().unwrap().span.start..mock.module.as_ref().unwrap().span.end], "ai");
    assert_eq!(&source[mock.target.span.start..mock.target.span.end], "lookup");
}

#[test]
fn a_qualified_mock_keeps_its_effect_row() {
    let source = "import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String uses search:\n    return id\n";
    let tokens = lex(source).unwrap();
    let (file, errors) = parse_file(&tokens);
    assert!(errors.is_empty(), "{errors:#?}");
    let Decl::Mock(mock) = &file.decls[1] else { panic!() };
    assert_eq!(mock.effect_row.effects.len(), 1);
}

/// A mock of a name of the file, or imported with `use`, has no module.
#[test]
fn a_mock_by_name_has_no_module() {
    let source = "import \"./ai\" as ai use lookup\n\nmock lookup(id: String) -> String:\n    return \"doc \" + id\n";
    assert_eq!(mocks_of(source), [(None, "lookup".to_string())]);
}

/// A module reaches its members one level down, as a call does, so a
/// third part is refused with what a mock names.
#[test]
fn a_mock_with_three_parts_is_refused() {
    let source = "import \"./ai\" as ai\n\nmock ai.tools.lookup(id: String) -> String:\n    return id\n";
    let errors = errors_of(source);
    assert!(
        errors.first().is_some_and(|e| e.starts_with(
            "E0056 found `.`, expected `(` after the mock's name: a mock names a tool or a prompt as a call does, `mock lookup(...)` or, through a module imported whole, `mock ai.lookup(...)`"
        )),
        "{errors:#?}"
    );
}
