//! A destructuring statement runs on both engines with the same result.
//! The interpreter binds the pattern as `match` does; native code binds
//! each name to its path of field reads, typed by the checker
//! (`corvid_codegen_cl::destructure_lets`). These programs cover where the
//! two readings could differ: a field that is itself a record, taken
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
