//! `Type.field.check(value)`: a field's rule, asked before a value is
//! stored (`docs/proposals/ask-a-rule-before-storing.md`).
//!
//! The call is `Result<T, Refused>`, `T` being the field's type, for a
//! record's field and a table's column alike. A value of another type, a
//! field with no rule, a field that is not declared and a field whose
//! value may not be shown are each a plain compile error. `Refused` is a
//! built-in a program can write, and a program's own type of that name
//! stays its own.

use super::check;
use crate::errors::{TypeErrorKind, TypeWarningKind};
use crate::types::Type;

const PERSON: &str = "type Person:
    name: String where len_between(2, 60)
    points: Int where between(1, 9)
    note: String
";

fn messages(checked: &crate::Checked) -> Vec<String> {
    checked.errors.iter().map(|error| error.kind.message()).collect()
}

/// The type the checker gave the one `check` call of a program.
fn type_of_the_check(checked: &crate::Checked) -> Type {
    let mut found: Vec<&Type> = checked.types.values().filter(|ty| matches!(ty, Type::Result(_, error) if **error == Type::Refused)).collect();
    found.dedup();
    assert!(!found.is_empty(), "no `Result<_, Refused>` among the checked expressions");
    found[0].clone()
}

#[test]
fn asking_a_rule_gives_the_value_or_a_refusal() {
    let checked = check(&format!(
        "{PERSON}
agent tidy(name: String) -> Result<String, Refused>:
    return Person.name.check(name.trim().to_upper())

agent keep(points: Int) -> Result<Int, Refused>:
    kept = Person.points.check(points)?
    return Ok(kept + 0)

agent say(name: String) -> String:
    return match Person.name.check(name):
        Ok(kept) -> kept
        Err(refused) -> refused.field + \" breaks \" + refused.rule + \": \" + refused.message + \" It was \" + refused.found
"
    ));
    assert!(checked.errors.is_empty(), "{:?}", messages(&checked));
    assert!(checked.warnings.iter().all(|warning| !matches!(warning.kind, TypeWarningKind::BuiltinTypeHidden { .. })), "{:?}", checked.warnings);
    assert_eq!(checked.rule_checks.len(), 3, "each call is recorded for lowering");
}

#[test]
fn the_call_is_a_result_of_the_fields_type_and_a_refusal() {
    let text = check(&format!("{PERSON}\nagent tidy(name: String) -> Result<String, Refused>:\n    return Person.name.check(name)\n"));
    assert_eq!(type_of_the_check(&text), Type::Result(Box::new(Type::String), Box::new(Type::Refused)));
    let number = check(&format!("{PERSON}\nagent keep(points: Int) -> Result<Int, Refused>:\n    return Person.points.check(points)\n"));
    assert_eq!(type_of_the_check(&number), Type::Result(Box::new(Type::Int), Box::new(Type::Refused)));
}

#[test]
fn a_tables_column_is_asked_as_a_records_field_is() {
    let checked = check(
        "database people:
    engine: sqlite
    location: \"people.sqlite\"

table Member in people:
    key id: Int numbered
    name: String where len_between(2, 60)

agent join(name: String) -> Result<Member, Refused>:
    tidy = Member.name.check(name.trim().to_upper())?
    return Ok(Member.add(tidy))
",
    );
    assert!(checked.errors.is_empty(), "{:?}", messages(&checked));
}

#[test]
fn a_value_of_another_type_is_a_plain_error() {
    let checked = check(&format!("{PERSON}\nagent tidy(points: Int) -> Result<String, Refused>:\n    return Person.name.check(points)\n"));
    assert_eq!(messages(&checked), ["type mismatch in argument to `Person.name.check`: expected `String`, got `Int`"]);
}

#[test]
fn the_call_takes_the_one_value() {
    let checked = check(&format!("{PERSON}\nagent tidy(name: String) -> Result<String, Refused>:\n    return Person.name.check(name, name)\n"));
    assert!(
        checked.errors.iter().any(|error| matches!(&error.kind, TypeErrorKind::ArityMismatch { callee, expected: 1, got: 2 } if callee == "Person.name.check")),
        "{:?}",
        messages(&checked)
    );
}

#[test]
fn a_field_with_no_rule_has_nothing_to_ask() {
    let checked = check(&format!("{PERSON}\nagent tidy(note: String) -> Result<String, Refused>:\n    return Person.note.check(note)\n"));
    assert_eq!(messages(&checked), ["`Person.note.check(...)` cannot ask a rule: the field declares no rule"]);
    let error = &checked.errors[0].kind;
    assert_eq!(error.code(), "E0410");
    assert_eq!(error.hint().as_deref(), Some("write a rule on the field, such as `note: String where ...`, or use the value as it is"));
}

#[test]
fn a_field_the_type_does_not_declare_is_named() {
    let checked = check(&format!("{PERSON}\nagent tidy(name: String) -> Result<String, Refused>:\n    return Person.nmae.check(name)\n"));
    assert!(
        checked.errors.iter().any(|error| matches!(&error.kind, TypeErrorKind::UnknownField { struct_name, field, nearest }
            if struct_name == "Person" && field == "nmae" && nearest.as_deref() == Some("name"))),
        "{:?}",
        checked.errors
    );
}

/// A refusal shows the value it refused, so a rule is never asked about a
/// secret. Untrusted text never reaches a refusal either: a field cannot
/// be declared to hold it, and it is not a value of a `String` field.
#[test]
fn a_secret_field_is_refused_by_name_and_untrusted_text_is_no_value_of_the_field() {
    let secret = check(
        "calc long_enough(key: Secret) -> Bool:
    return true

type Account:
    key: Secret where long_enough

agent keep(key: Secret) -> Result<Secret, Refused>:
    return Account.key.check(key)
",
    );
    assert_eq!(
        messages(&secret),
        ["`Account.key.check(...)` cannot ask a rule: the field holds a `Secret`, and a refusal shows the value it refused; a secret is never shown"]
    );
    let untrusted = check(&format!("{PERSON}\nagent keep(heard: Segment) -> Result<String, Refused>:\n    return Person.name.check(heard.text)\n"));
    assert_eq!(messages(&untrusted), ["type mismatch in argument to `Person.name.check`: expected `String`, got `Tainted<String>`"]);
}

/// `Refused` became a built-in name. A program that already declares a
/// type of that name keeps its own, with its own fields, and is told
/// where it asks a rule that what `check` returns is the built-in one.
#[test]
fn a_programs_own_refused_stays_its_own() {
    let checked = check(
        "type Refused:
    reason: String
    code: Int

agent refuse(reason: String) -> Result<Int, Refused>:
    return Err(Refused(reason, 7))

agent say(refused: Refused) -> String:
    return refused.reason + refused.code.to_string()
",
    );
    assert!(checked.errors.is_empty(), "{:?}", messages(&checked));
    let hidden: Vec<&str> = checked
        .warnings
        .iter()
        .filter_map(|warning| match &warning.kind {
            TypeWarningKind::BuiltinTypeHidden { name } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(hidden, ["Refused"], "said once, where the type is declared");

    let asking = check(&format!(
        "{PERSON}
type Refused:
    reason: String

agent tidy(name: String) -> String:
    return match Person.name.check(name):
        Ok(kept) -> kept
        Err(refused) -> refused.message
"
    ));
    assert!(asking.errors.is_empty(), "the built-in's fields are read: {:?}", messages(&asking));
    let said = asking.warnings.iter().filter(|warning| matches!(&warning.kind, TypeWarningKind::BuiltinTypeHidden { name } if name == "Refused")).count();
    assert_eq!(said, 2, "at the declaration and where the rule is asked: {:?}", asking.warnings);
}

#[test]
fn a_refusal_is_made_only_by_asking_a_rule() {
    let built = check("agent make() -> Refused:\n    return Refused(\"name\", \"r\", \"m\", \"f\")\n");
    assert_eq!(messages(&built), ["cannot call a value of type `Refused`"]);
    let read = check("type Kept:\n    why: Refused\n\nagent read(text: String) -> Result<Kept, JsonError>:\n    return Kept.from_json(text)\n");
    assert!(
        messages(&read).iter().any(|message| message.contains("a `Refused` is produced by asking a field's rule with `check`, not read from JSON")),
        "{:?}",
        messages(&read)
    );
}

/// A value's own method named `check` is not taken for a rule: only a
/// field named through its type is.
#[test]
fn only_a_field_named_through_its_type_is_asked() {
    let checked = check(&format!("{PERSON}\nagent tidy(person: Person) -> Result<String, Refused>:\n    return person.name.check(person.name)\n"));
    assert!(!checked.errors.is_empty() && checked.rule_checks.is_empty(), "{:?}", messages(&checked));
}

/// A `Refused` a program builds itself is refused with how to get one.
#[test]
fn a_refused_built_by_hand_is_told_what_makes_one() {
    let checked = super::check("action a(name: String) -> Result<String, Refused> requires anyone:
    return Err(Refused(\"name\", \"r\", \"m\", \"f\"))
");
    let hints: Vec<String> = checked.errors.iter().filter_map(|error| error.kind.hint()).collect();
    assert!(hints.iter().any(|hint| hint.starts_with("only `check` makes a `Refused`: ask a field's rule with `Type.field.check(value)?`")), "{:?}", checked.errors);
}

/// A type the program declares as `Refused` hides the built-in one. The
/// two are told apart where they meet: the message read "declared
/// `Result<String, Refused>`, but the body returns `Result<String,
/// Refused>`".
#[test]
fn a_hidden_built_in_type_is_told_apart_from_the_one_that_hides_it() {
    let checked = check(&format!("type Refused:
    why: String

{PERSON}
agent rename(name: String) -> Result<String, Refused>:
    return Person.name.check(name)
"));
    let told: Vec<_> = checked.errors.iter().map(|error| (error.kind.message(), error.kind.hint().unwrap_or_default())).collect();
    assert!(
        told.iter().any(|(message, hint)| {
            message == "type mismatch in the value returned: expected the `Refused` that this file declares, got the `Refused` that Corvid itself declares"
                && hint.contains("Give yours another name")
        }),
        "{told:#?}"
    );
}
