//! A mismatch names the choice the author wrote, including nested choices.
fn mismatch(value: &str) -> (String, String) {
    let source = format!("agent choose(flag: Bool) -> Int:\n    return {value}\n");
    let tokens = corvid_syntax::lex(&source).unwrap();
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "{errors:?}");
    let checked = corvid_types::typecheck(&file, &corvid_resolve::resolve(&file));
    assert_eq!(checked.errors.len(), 1, "{:?}", checked.errors);
    let kind = &checked.errors[0].kind;
    assert_eq!(kind.code(), "E0208");
    (kind.message(), kind.hint().expect("a next step"))
}

#[test]
fn the_two_sides_of_a_conditional_are_named() {
    for value in [
        "1 if flag else \"small\"",
        "2 if flag else 1 if flag else \"small\"",
    ] {
        let (message, hint) = mismatch(value);
        assert_eq!(
            message,
            "the two sides of this `if ... else` are `Int` and `String`"
        );
        assert!(hint.contains("same type"), "{hint}");
        assert!(!hint.contains("match arm"));
    }
}

#[test]
fn a_written_boolean_match_still_names_the_arm() {
    let (message, _) = mismatch("match flag:\n        true -> 1\n        false -> \"small\"");
    assert!(message.contains("match arm result"), "{message}");
}
