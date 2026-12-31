//! A destructuring statement runs on both engines with the same result.
//! Both engines bind each name from the checker's typed bindings, a path of
//! field reads: the interpreter reads each step as `value.field` does, and
//! native code lowers the same paths (`corvid_codegen_cl::destructure_lets`).
//! These programs cover where the two could still differ: a field that is itself a record, taken
//! apart in turn; a field whose type is a choice, under a new name; `..`;
//! a name that shadows an outer one of another type; names kept after the
//! value is rebound; a loop; and a grounded record whose fields are read
//! grounded.
//! Each built binary must release everything it made.

#[test]
fn destructuring_records_matches_the_interpreter() {
    super::assert_parity_bool_without_tools(include_str!("destructuring.cor"), true);
}

/// A grounded record taken apart: each name is grounded by the record's
/// sources, so `name` is accepted where a `Grounded<String>` is required,
/// on both engines.
#[test]
fn destructuring_a_grounded_record_reads_its_fields_grounded_on_both_engines() {
    let (interpreted, compiled) = super::grounded_comparisons::run_both(
        r#"
agent quoted(text: Grounded<String>) -> String:
    return "'" + text + "'"

agent main() -> String:
    Shade { name, warm } = describe(grounded_echo("red"))
    return quoted(name) + " " + warm.to_string()
"#,
    );
    assert_eq!(interpreted, "'red' true");
    assert_eq!(compiled, interpreted);
}

/// A record holding a `RegexMatch`, taken apart: the name bound to the
/// match is a match native code builds as its own record, so it reads as
/// one, the same on both engines. Such a program once did not build.
#[test]
fn destructuring_a_record_holding_a_regex_match_matches_the_interpreter() {
    let out = super::scalar_harness::assert_parity_text(
        r#"
type Hit:
    found: RegexMatch
    line: Int

agent main() -> String:
    words = ""
    for found in "id=7, id=42".find_all_regex("id=(\\d+)"):
        Hit { found, line } = Hit(found, 3)
        words = words + found.text + "@" + found.start.to_string() + ":" + line.to_string() + ";"
    return words
"#,
    );
    assert_eq!(out, "id=7@0:3;id=42@6:3;");
}
