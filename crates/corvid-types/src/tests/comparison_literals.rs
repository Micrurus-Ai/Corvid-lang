//! A side of a comparison written only as literals takes the other
//! side's type, as an annotated binding gives one its type: `Some(10)`
//! against an `Option<Decimal>`, a text literal against a `TimeZone` or
//! `Currency`, a list of them against a list.

use super::*;

fn errors(src: &str) -> Vec<String> {
    check(src).errors.iter().map(|e| e.message()).collect()
}

#[test]
fn a_literal_compares_with_the_type_on_the_other_side() {
    for src in [
        "agent f(price: Option<Decimal>) -> Bool:\n    return price == Some(10)\n",
        "agent f(price: Option<Decimal>) -> Bool:\n    return Some(10.50) != price\n",
        "agent f(price: Option<Decimal>) -> Bool:\n    return price == None\n",
        "agent f(home: TimeZone) -> Bool:\n    return home == \"Europe/Berlin\"\n",
        "agent f(code: Currency) -> Bool:\n    return \"USD\" != code\n",
        "agent f(homes: List<TimeZone>) -> Bool:\n    return homes == [\"Europe/Berlin\", \"UTC\"]\n",
        "agent f(found: Result<Decimal, String>) -> Bool:\n    return found == Ok(2.50)\n",
    ] {
        assert_eq!(errors(src), Vec::<String>::new(), "{src}");
    }
}

/// Re-reading the literal checks it as the other side's type would, so
/// a literal that is not one is an error that names it.
#[test]
fn a_literal_that_is_not_the_other_side_s_type_is_still_an_error() {
    let found = errors("agent f(home: TimeZone) -> Bool:\n    return home == \"Europe/Nowhere\"\n");
    assert!(found.iter().any(|m| m.contains("`Europe/Nowhere` is not a time zone")), "{found:?}");
    let found = errors("agent f(count: Option<Int>) -> Bool:\n    return count == Some(\"ten\")\n");
    assert!(!found.is_empty(), "a text literal is not an Int: {found:?}");
}

/// Only literals are re-read: a computed value keeps its own type.
#[test]
fn a_computed_side_is_not_re_read() {
    let found = errors("agent f(home: TimeZone, name: String) -> Bool:\n    return home == name\n");
    assert!(!found.is_empty(), "a String variable is not a TimeZone: {found:?}");
}

/// A secret and text never mix, literal or not.
#[test]
fn a_text_literal_never_compares_with_a_secret() {
    let found = errors("agent f(key: Secret) -> Bool:\n    return key == \"whsec_x\"\n");
    assert!(found.iter().any(|m| m.contains("`Secret` and `String`")), "{found:?}");
}

/// `[] + items` and `items + []`: the empty list takes the type of the
/// list beside it, so no expression is left with an unknown element type
/// for a backend to stop on.
#[test]
fn an_empty_list_beside_a_list_takes_its_type() {
    for src in [
        "agent f(items: List<Int>) -> List<Int>:\n    return [] + items\n",
        "agent f(items: List<Int>) -> List<Int>:\n    return items + []\n",
        "agent f(items: List<String>) -> List<String>:\n    return [] + items + []\n",
    ] {
        let checked = check(src);
        assert!(checked.errors.is_empty(), "{src}: {:?}", checked.errors);
        let untyped: Vec<_> =
            checked.types.values().filter(|ty| ty.mentions(&|part| matches!(part, Type::Unknown))).collect();
        assert!(untyped.is_empty(), "{src}: {untyped:?}");
    }
    // A list of another type beside it is still refused.
    let found = errors("agent f(items: List<Int>) -> List<String>:\n    return [] + items\n");
    assert!(!found.is_empty(), "{found:?}");
}

/// A `Result` written inline as an argument takes both its types from the
/// parameter, through nested constructors: `Ok(Err("missing"))` against a
/// `Result<Result<Int, String>, Bool>`. A payload of the wrong type is
/// still an error.
#[test]
fn an_inline_result_takes_its_types_from_the_parameter_through_nesting() {
    let source = "agent consume(value: Result<Result<Int, String>, Bool>) -> Int:\n    return 1\n\nagent caller() -> Result<Int, Float>:\n    return Ok(consume(Ok(Err(\"missing\"))))\n";
    let checked = check(source);
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
    for (literal, expected) in [("Err(\"missing\")", "Result<Int, String>"), ("Ok(Err(\"missing\"))", "Result<Result<Int, String>, Bool>")] {
        let start = source.find(literal).unwrap();
        let span = corvid_ast::Span::new(start, start + literal.len());
        assert_eq!(checked.types[&span].display_name(), expected, "{literal}");
    }
    assert!(!errors(&source.replace("Err(\"missing\")", "Err(true)")).is_empty());
}

/// A literal with an exponent is a `Float` wherever a `Float` is, and is
/// not taken for a whole number too large for `Int`.
#[test]
fn a_float_literal_with_an_exponent_is_a_float() {
    for src in [
        "agent f() -> Float:\n    return 1e9\n",
        "agent f() -> Float:\n    x: Float = 2.5e-3\n    return x * 1E3\n",
        "agent f(x: Float) -> Bool:\n    return x < 1e-9\n",
    ] {
        assert_eq!(errors(src), Vec::<String>::new(), "{src}");
    }
    // It is not an Int.
    assert!(!errors("agent f() -> Int:\n    return 1e3\n").is_empty());
}

/// Exhaustiveness ends for a type that contains itself: a column every
/// arm takes whole is not taken apart, layer inside layer, for ever.
#[test]
fn a_match_over_a_type_that_contains_itself_is_checked() {
    let node = "type Node:\n    value: Int\n    next: Option<Node>\n\n";
    let whole = format!("{node}agent f(found: Result<Node, String>) -> Int:\n    return match found:\n        Ok(node) -> node.value\n        Err(reason) -> 0\n");
    assert_eq!(errors(&whole), Vec::<String>::new());
    let inside = format!("{node}agent f(found: Option<Node>) -> Int:\n    return match found:\n        Some(node) -> node.value\n        None -> 0\n");
    assert_eq!(errors(&inside), Vec::<String>::new());
    let missing = format!("{node}agent f(found: Option<Node>) -> Int:\n    return match found:\n        Some(node) -> node.value\n");
    assert!(!errors(&missing).is_empty(), "`None` is not covered");
}
