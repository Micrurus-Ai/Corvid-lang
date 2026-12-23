//! B09 Refine-2: native code holds every refined value to its refinement,
//! as the interpreter does. A value in range builds the same record on
//! both tiers; one out of range stops both with the same message, where
//! the record is built or the field assigned.

use super::scalar_harness::{assert_parity_stop, assert_parity_text};

const SEARCH: &str = "type Search:\n    query: String where len_between(1, 20)\n    limit: Int where between(1, 50)\n\n";

fn program(body: &str) -> String {
    format!("{SEARCH}{body}")
}

#[test]
fn a_value_in_range_builds_the_same_record_on_both_tiers() {
    let text = assert_parity_text(&program(
        "agent widen(n: Int) -> Int:\n    search = Search(\"dune\", n)\n    search.limit = search.limit + 10\n    return search.limit\n\nagent main() -> Int:\n    return widen(25)\n",
    ));
    assert_eq!(text, "35");
}

#[test]
fn an_int_out_of_range_stops_where_the_record_is_built() {
    assert_parity_stop(
        &program("agent build(n: Int) -> Int:\n    search = Search(\"dune\", n)\n    return search.limit\n\nagent main() -> Int:\n    return build(500)\n"),
        "`Search.limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses)",
    );
}

#[test]
fn a_field_assignment_out_of_range_stops_there() {
    assert_parity_stop(
        &program("agent shrink(n: Int) -> Int:\n    search = Search(\"dune\", 10)\n    search.limit = n\n    return search.limit\n\nagent main() -> Int:\n    return shrink(0 - 3)\n"),
        "`Search.limit`: Write a number between 1 and 50 (this value is -3, which `between(1, 50)` refuses)",
    );
}

/// A text value is shown as the interpreter shows it: quoted, with a
/// quote inside escaped.
#[test]
fn a_string_out_of_length_stops_with_the_value_quoted() {
    assert_parity_stop(
        &program("agent name(q: String) -> Int:\n    search = Search(q, 5)\n    return search.limit\n\nagent main() -> Int:\n    return name(\"a \\\"long\\\" query of many words\")\n"),
        "`Search.query`: Write text of 1 to 20 characters (this value is \"a \\\"long\\\" query of many words\", which `len_between(1, 20)` refuses)",
    );
}

/// A rule without `else` words is told in the plain sentence a server
/// says for it, with the rule as the source spells it after the value,
/// the same on both tiers (readiness item 291).
#[test]
fn a_rule_without_words_is_told_in_plain_words_on_both_tiers() {
    assert_parity_stop(
        "type Order:\n    name: String where len_between(1, 10) and not_blank\n\nagent named(name: String) -> String:\n    return Order(name).name\n\nagent main() -> String:\n    return named(\"   \")\n",
        "`Order.name`: Write text of 1 to 10 characters that is not blank (this value is \"   \", which `len_between(1, 10) and not_blank` refuses)",
    );
}

const BOARD: &str ="type BoardError:\n    | ColumnFull(limit: Int where between(1, 50))\n    | Closed\n\n";

/// A variant's payload field takes a refinement as a record field does:
/// in range it builds the same value on both tiers, and out of range it
/// stops both where the variant is built, naming the variant.
#[test]
fn a_variant_payload_holds_its_refinement_on_both_tiers() {
    let text = assert_parity_text(&format!(
        "{BOARD}agent limit_of(n: Int) -> Int:\n    e = ColumnFull(n)\n    return match e:\n        ColumnFull(limit) -> limit\n        Closed -> 0\n\nagent main() -> Int:\n    return limit_of(12)\n"
    ));
    assert_eq!(text, "12");
    assert_parity_stop(
        &format!("{BOARD}agent build(n: Int) -> Int:\n    e = ColumnFull(n)\n    return match e:\n        ColumnFull(limit) -> limit\n        Closed -> 0\n\nagent main() -> Int:\n    return build(80)\n"),
        "`ColumnFull.limit`: Write a number between 1 and 50 (this value is 80, which `between(1, 50)` refuses)",
    );
}

/// Refined parameters (PR-2): native code checks a parameter's
/// refinement when a call starts, with the interpreter's message, and
/// lets a value in range through.
#[test]
fn a_refined_parameter_admits_a_value_in_range_on_both_tiers() {
    let text = assert_parity_text(
        "agent page(limit: Int where between(1, 50), term: String where len_between(1, 20)) -> Int:\n    return limit + term.length()\n\nagent main() -> Int:\n    n = 40\n    return page(n + 2, \"dune\")\n",
    );
    assert_eq!(text, "46");
}

#[test]
fn a_computed_argument_outside_a_parameter_refinement_stops_the_call() {
    assert_parity_stop(
        "agent page(limit: Int where between(1, 50)) -> Int:\n    return limit\n\nagent main() -> Int:\n    n = 25\n    return page(n * 20)\n",
        "`limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`)",
    );
    assert_parity_stop(
        "agent titled(name: String where len_between(1, 5)) -> Int:\n    return name.length()\n\nagent main() -> Int:\n    words = \"too \" + \"long\"\n    return titled(words)\n",
        "`name`: Write text of 1 to 5 characters (this value is \"too long\", which `len_between(1, 5)` refuses, in this call to `titled`)",
    );
}

/// A `List` parameter's length refinement holds on both tiers: a list in
/// range runs, and one too long stops the call with its count.
#[test]
fn a_list_parameter_holds_its_length_refinement_on_both_tiers() {
    let text = assert_parity_text(
        "agent count(names: List<String> where len_between(1, 3)) -> Int:
    return names.length()

agent main() -> Int:
    return count([\"a\", \"b\"])
",
    );
    assert_eq!(text, "2");
    assert_parity_stop(
        "agent count(names: List<String> where len_between(1, 3)) -> Int:
    return names.length()

agent main() -> Int:
    names = [\"a\", \"b\", \"c\", \"d\"]
    return count(names)
",
        "`names`: Send a list of 1 to 3 items (this value is a list of 4 items, which `len_between(1, 3)` refuses, in this call to `count`)",
    );
}

/// A tool's refined parameter is checked before the tool runs, natively
/// through the runtime call as on the interpreter.
#[test]
fn a_tool_argument_outside_its_refinement_stops_before_the_tool_runs() {
    assert_parity_stop(
        "tool double_int(n: Int where between(1, 50)) -> Int\n\nagent main() -> Int:\n    n = 250\n    return double_int(n * 2)\n",
        "`n`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `double_int`)",
    );
}

/// A rule native code does not measure on its type stops the build,
/// naming both, where it would otherwise build a program that keeps the
/// value unchecked while the interpreter stops it. The checker admits no
/// such pair today, so the test swaps one in after checking: a rule added
/// later without its native check meets this refusal.
#[test]
fn a_rule_native_code_cannot_check_on_its_type_stops_the_build() {
    let mut ir = super::ir_of(
        "agent titled(name: String where len_between(1, 5)) -> Int:\n    return name.length()\n\nagent main() -> Int:\n    return titled(\"dune\")\n",
    );
    let titled = ir.agents.iter_mut().find(|agent| agent.name == "titled").expect("the agent `titled`");
    titled.params[0].refinement = Some(corvid_ast::Refinement::Between { min: 1, max: 50, message: None });
    let tmp = tempfile::tempdir().expect("tempdir");
    let error = corvid_codegen_cl::build_native_to_disk(&ir, "corvid_unchecked_rule", &tmp.path().join("prog"), &[])
        .expect_err("a rule native code cannot check is refused, never passed over");
    let message = error.to_string();
    assert!(message.contains("checking the rule `between(1, 50)` on a `String`"), "{message}");
}
