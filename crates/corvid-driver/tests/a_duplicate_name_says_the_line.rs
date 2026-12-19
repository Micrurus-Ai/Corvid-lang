//! A name declared twice is reported with the line of the first
//! declaration and what each of the two is. Found by testers on
//! 2026-12-18: an `identity` and a `database` both named `bakery` gave
//! "duplicate declaration `bakery` (first declared at [48..254])", a
//! range of bytes, with no word that the two share one set of names.

use corvid_driver::{compile, render_all_pretty, Diagnostic};
use std::path::Path;

fn found(source: &str) -> Vec<Diagnostic> {
    let diagnostics = compile(source).diagnostics;
    println!("{}", render_all_pretty(&diagnostics, Path::new("bakery.cor"), source));
    diagnostics
}

fn duplicates(source: &str) -> Vec<String> {
    found(source).into_iter().filter(|d| d.code == "E0302").map(|d| d.message).collect()
}

const AN_IDENTITY_AND_A_DATABASE: &str = r#"traces: none

identity bakery:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        baker: "orders.edit"

database bakery:
    engine: sqlite
    location: "bakery.sqlite"
"#;

#[test]
fn two_kinds_of_declaration_with_one_name_are_each_named() {
    assert_eq!(
        duplicates(AN_IDENTITY_AND_A_DATABASE),
        ["duplicate declaration `bakery`: `bakery` is already the name of the identity declared on line 3; a database needs a name of its own, because every declaration in a file shares one set of names"]
    );
}

#[test]
fn two_declarations_of_one_kind_are_told_the_line_of_the_first() {
    let source = "tool get_order(id: String) -> String\n\n\ntool get_order(id: String) -> String\n";
    assert_eq!(
        duplicates(source),
        ["duplicate declaration `get_order`: there is already a tool named `get_order`, declared on line 1; give one of the two another name"]
    );
}

#[test]
fn a_method_declared_twice_or_named_as_a_field_says_the_line() {
    let of_code = |source: &str, code: &str| -> Vec<String> {
        found(source).into_iter().filter(|d| d.code == code).map(|d| d.message).collect()
    };
    let twice = "type Order:\n    amount: Int\n\nextend Order:\n    public agent total(o: Order) -> Int:\n        return o.amount\n    public agent total(o: Order) -> Int:\n        return o.amount\n";
    assert_eq!(of_code(twice, "E0321"), ["duplicate method `total` on type `Order` (first declared on line 5)"]);

    let as_a_field = "type Order:\n    amount: Int\n\nextend Order:\n    public agent amount(o: Order) -> Int:\n        return 1\n";
    assert_eq!(
        of_code(as_a_field, "E0322"),
        ["method `amount` on type `Order` collides with a field of the same name (declared on line 2)"]
    );
}

#[test]
fn no_message_shows_a_range_of_bytes() {
    for source in [AN_IDENTITY_AND_A_DATABASE, "agent a() -> Int:\n    return 1\n\nagent a() -> Int:\n    return 2\n"] {
        for diagnostic in found(source) {
            assert!(!diagnostic.message.contains(".."), "{}", diagnostic.message);
        }
    }
}

#[test]
fn a_mistake_beside_the_duplicate_is_still_reported() {
    let source = format!("{AN_IDENTITY_AND_A_DATABASE}\nagent main() -> Int:\n    return missing\n");
    let codes: Vec<&str> = found(&source).iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0302") && codes.contains(&"E0301"), "{codes:?}");
}
