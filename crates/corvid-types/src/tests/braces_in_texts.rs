//! `"hi {name}"` outside a prompt is the characters, and says so: the
//! value is joined with `+`.

use super::check;
use crate::errors::TypeWarningKind;

/// The hint of each such warning.
fn told(src: &str) -> Vec<String> {
    let checked = check(src);
    assert!(checked.errors.is_empty(), "{src}\n{:?}", checked.errors);
    checked
        .warnings
        .iter()
        .filter(|warning| matches!(warning.kind, TypeWarningKind::NameInBracesIsText { .. }))
        .map(|warning| warning.kind.hint().unwrap())
        .collect()
}

#[test]
fn a_name_in_braces_is_told_how_its_value_is_joined_and_that_line_is_right() {
    for (text, joined) in [
        ("\"hi {name}\"", "\"hi \" + name"),
        ("\"{name}: {count} books\"", "name + \": \" + count.to_string() + \" books\""),
        ("\"{ name } owes {price}, {late}\"", "name + \" owes \" + price.to_string() + \", \" + late.to_string()"),
    ] {
        let program = |line: &str| format!("calc say(name: String, count: Int, price: Decimal, late: Bool) -> String:
    return {line}
");
        assert_eq!(told(&program(text)), [format!("to put the value there, write `{joined}`")], "{text}");
        assert!(told(&program(joined)).is_empty(), "{joined}");
    }
}

#[test]
fn a_field_and_a_text_with_quotes_are_told_the_rule() {
    let hints = told("type Book:\n    title: String\n\ncalc say(book: Book) -> String:\n    return \"on {book.title}\"\n");
    assert!(hints.len() == 1 && hints[0].contains("`\"...\" + book.title`"), "{hints:?}");
    let hints = told("calc say(name: String) -> String:\n    return \"<b class=\\\"x\\\">{name}</b>\"\n");
    assert!(hints.len() == 1 && hints[0].contains("`\"...\" + name`"), "{hints:?}");
}

#[test]
fn a_text_whose_braces_are_meant_says_nothing() {
    for body in [
        "return \"{\\\"answer\\\": 1} and {other}\" + name",
        "return \"hi {name}\".replace(\"{name}\", name)",
        "return fill(\"hi {name}\", name)",
        "return name.replace_regex(\"(?<name>[a-z]+)\", \"${name}\")",
    ] {
        let src = format!("calc fill(pattern: String, value: String) -> String:\n    return pattern + value\n\ncalc say(name: String) -> String:\n    {body}\n");
        assert_eq!(told(&src), Vec::<String>::new(), "{body}");
    }
    // A prompt's text is where braces hold a value.
    assert!(told("prompt greet(name: String) -> String:\n    \"Say hi to {name}.\"\n").is_empty());
}

/// A lambda and a `match` arm read the names of the body around them.
#[test]
fn a_name_of_the_body_around_a_lambda_or_an_arm_is_told_too() {
    for body in [
        "return [1].map(n -> \"hi {name}\").join(\", \")",
        "return match found:
        Some(n) -> \"hi {name}\"
        None -> \"\"",
    ] {
        let src = format!("calc say(name: String, found: Option<Int>) -> String:
    {body}
");
        assert_eq!(told(&src), ["to put the value there, write `\"hi \" + name`"], "{body}");
    }
}

#[test]
fn a_name_handed_to_another_call_does_not_hide_the_mistake() {
    let src = "calc fill(pattern: String) -> String:\n    return pattern\n\ncalc say(name: String) -> String:\n    return fill(\"hi {name}\") + fill(name)\n";
    assert_eq!(told(src), ["to put the value there, write `\"hi \" + name`"]);
}

#[test]
fn a_name_of_a_routes_address_is_read_from_path() {
    let src = "traces: none

server shop:
    timeout: 30s
    route GET \"/hi/{name}\" -> json String:
        return \"hi {name}\"
";
    let hints = told(src);
    assert!(hints.len() == 1 && hints[0].contains("`\"...\" + path.name`"), "{hints:?}");
}
