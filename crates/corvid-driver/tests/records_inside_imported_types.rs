//! A record declared in an imported file keeps its identity when it is
//! inside another type: a list, an option, a map or a result of it.
//!
//! Lowering merges every file's declarations into one numbering. An
//! expression's type once had its record moved into that numbering only
//! when the record was the whole type, so `Field` was renumbered and the
//! `Field` inside `List<Field>` was not. The list then named a record the
//! built program did not have: native code refused `append` on it, as
//! "`append` on `List<struct>`", and the same function written in the
//! program's own file was built.
//!
//! Each program here runs on the interpreter and as a built binary, the
//! two answers are compared, and the binary frees everything it made.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;

const FIELDS: &str = "\
public type Field:
    name: String
    low: Int

public calc fields_of(names: List<String>) -> List<Field>:
    fields: List<Field> = []
    for name in names:
        fields.append(Field(name, name.length()))
    return fields

public calc first_of(fields: List<Field>) -> Option<Field>:
    found: Option<Field> = None
    for field in fields:
        if found == None:
            found = Some(field)
    return found

public calc checked(field: Field) -> Result<Field, String>:
    if field.low > 1:
        return Ok(field)
    return Err(field.name + \" is too low\")

public calc by_name(fields: List<Field>) -> Map<String, Field>:
    named: Map<String, Field> = {}
    for field in fields:
        named[field.name] = field
    return named
";

/// What `main` answers on the interpreter and as a built binary.
async fn both_ways(main: &str) -> (String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("fields.cor"), FIELDS).expect("write module");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).expect("write main");

    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let interpreted = run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("runs on the interpreter");

    corvid_driver::native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stderr={stderr}");
    // Every record, list, option and map the program made is freed.
    let count = |name: &str| -> i64 {
        stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
    };
    assert_eq!(count("ALLOCS"), count("RELEASES"), "{stderr}");
    (interpreted.to_string(), String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[track_caller]
fn assert_same(answers: (String, String), expected: &str) {
    assert_eq!(answers.0, expected, "the interpreter's answer");
    assert_eq!(answers.1, expected, "the built binary's answer");
}

/// The shape `std:ui`'s `record_state` has: an imported function builds a
/// list of its own records with `append`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_imported_function_appends_its_own_records_to_a_list() {
    let answers = both_ways(
        "import \"./fields\" as fields\n\n\
         agent main() -> Int:\n    made = fields.fields_of([\"a\", \"bcd\"])\n    return made.length() * 10 + made[1].low\n",
    )
    .await;
    assert_same(answers, "23");
}

/// The importing file builds the list itself, from the imported record.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_importing_file_appends_imported_records_to_a_list() {
    let answers = both_ways(
        "import \"./fields\" as fields\n\n\
         agent main() -> Int:\n    made: List<fields.Field> = []\n    made.append(fields.Field(\"ab\", 4))\n    made.append(fields.Field(\"c\", 5))\n    return made.length() * 10 + made[0].low + made[1].low\n",
    )
    .await;
    assert_same(answers, "29");
}

/// An option, a result and a map of an imported record, made in the
/// imported file and read in the importing one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_option_a_result_and_a_map_of_an_imported_record() {
    let answers = both_ways(
        "import \"./fields\" as fields\n\n\
         agent main() -> Int:\n    made = fields.fields_of([\"ab\", \"cde\"])\n    first = match fields.first_of(made):\n        Some(field) -> field.low\n        None -> 0\n    kept = match fields.checked(made[1]):\n        Ok(field) -> field.low\n        Err(reason) -> 0\n    named = fields.by_name(made)\n    looked = match named[\"cde\"]:\n        Some(field) -> field.low\n        None -> 0\n    return first * 100 + kept * 10 + looked\n",
    )
    .await;
    assert_same(answers, "233");
}

/// A list written out in the importing file, of imported records, frees
/// its records with itself. Native code once freed the list alone: where
/// it picks how a list frees its items, it knew a record of the program's
/// own file and not one named from an imported file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_list_of_imported_records_written_out_frees_its_records() {
    let answers = both_ways(
        "import \"./fields\" as fields\n\n\
         agent main() -> Int:\n    made = [fields.Field(\"ab\", 4), fields.Field(\"c\", 5)]\n    kept: Option<fields.Field> = Some(fields.Field(\"d\", 6))\n    held = match kept:\n        Some(field) -> field.low\n        None -> 0\n    return made.length() * 10 + held\n",
    )
    .await;
    assert_same(answers, "26");
}
