//! A misspelt field is told the field it most likely meant (readiness 175):
//! "no field named `autor`" and, as its help, "did you mean `author`?".

use super::check;
use crate::errors::TypeErrorKind;

const BOOK: &str = "\
type Book:
    title: String
    author: String

agent main() -> String:
    b = Book(\"Dune\", \"Herbert\")
    return b.FIELD
";

fn unknown_field(field: &str) -> (Option<String>, Option<String>) {
    let checked = check(&BOOK.replace("FIELD", field));
    let error = checked.errors.into_iter().find(|e| matches!(e.kind, TypeErrorKind::UnknownField { .. })).expect("an unknown field");
    let TypeErrorKind::UnknownField { nearest, .. } = &error.kind else { unreachable!() };
    (nearest.clone(), error.kind.hint())
}

#[test]
fn a_misspelt_field_names_the_one_it_most_likely_meant() {
    let (nearest, help) = unknown_field("autor");
    assert_eq!(nearest.as_deref(), Some("author"));
    assert_eq!(help.as_deref(), Some("did you mean `author`?"));
    assert_eq!(unknown_field("ttile").0.as_deref(), Some("title"), "two letters swapped are one slip");
}

#[test]
fn a_misspelt_field_in_a_named_literal_names_the_one_it_most_likely_meant() {
    let source = "\
type Book:
    title: String
    author: String

agent main() -> String:
    b = Book { titel: \"Dune\", author: \"Herbert\" }
    return b.title
";
    let checked = check(source);
    let messages: Vec<String> = checked.errors.iter().map(|e| e.message()).collect();
    assert!(
        messages.iter().any(|m| m.contains("no field named `titel`") && m.contains("did you mean `title`?")),
        "{messages:?}"
    );
}

#[test]
fn a_name_close_to_no_field_is_not_guessed() {
    let (nearest, help) = unknown_field("publisher");
    assert_eq!(nearest, None);
    assert!(help.is_some_and(|help| help.contains("check the declaration of `Book`")));
}
