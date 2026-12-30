//! A name has a value before it is read, in a program read from a file:
//! the compile step `corvid run` and `corvid build` share refuses it, so
//! neither engine is handed it. Before, `corvid run` stopped at the read
//! with "local binding is unbound", and a built binary read a value that
//! was never given (a `for` loop's name read after the loop gave 0).

use corvid_driver::{compile_to_ir_with_config_at_path, Diagnostic};

fn compile(files: &[(&str, &str)], main: &str) -> Result<corvid_ir::IrFile, Vec<Diagnostic>> {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    compile_to_ir_with_config_at_path(main, &path, None)
}

/// Each `E0275`, with the text it points at in `source`.
fn refused(found: &[Diagnostic], source: &str) -> Vec<(String, String)> {
    found
        .iter()
        .filter(|d| d.code == "E0275")
        .map(|d| (d.message.clone(), source[d.span.start..d.span.end].to_string()))
        .collect()
}

#[test]
fn a_name_bound_only_in_a_loop_is_refused_before_either_engine_runs() {
    let main = "agent last_of(xs: List<Int>) -> Int:
    total = 0
    for item in xs:
        total = total + 1
        last = item
    return total + last

agent main() -> Int:
    empty: List<Int> = []
    return last_of(empty)
";
    let found = compile(&[], main).expect_err("the read is refused");
    assert_eq!(
        refused(&found, main),
        [(
            "`last` may have no value here: only the `for` loop above gives it one, and a loop may run zero times".to_string(),
            "last".to_string()
        )],
        "{found:#?}"
    );
    let hint = found.iter().find(|d| d.code == "E0275").and_then(|d| d.hint.clone());
    assert_eq!(
        hint.as_deref(),
        Some("give `last` a value before the `for` loop, such as `last = ...` with the value it should have otherwise, so every path to this line gives it one")
    );
}

/// A name a pattern binds belongs to its arm, so a read after the `match`
/// is refused where names are resolved (`E0346`), and once: this rule adds
/// nothing about a value some arm did not give.
#[test]
fn a_pattern_name_read_after_the_match_is_refused_in_a_file_program() {
    let main = "agent pick(r: Result<Int, String>) -> Int:
    n = match r:
        Ok(v) -> 1
        Err(_) -> 0
    return v + n

agent main() -> Int:
    return pick(Err(\"no\"))
";
    let found = compile(&[], main).expect_err("the read is refused");
    let codes: Vec<&str> = found.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E0346"], "{found:#?}");
    assert_eq!(&main[found[0].span.start..found[0].span.end], "v");
}

#[test]
fn an_imported_module_is_held_to_the_rule_too() {
    let helper = "public agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    return x
";
    let main = "import \"./helper\" use pick

agent main() -> Int:
    return pick(false)
";
    let found = compile(&[("helper.cor", helper)], main).expect_err("the imported read is refused");
    let in_helper: Vec<&Diagnostic> = found.iter().filter(|d| d.code == "E0275").collect();
    assert_eq!(in_helper.len(), 1, "{found:#?}");
    let (path, source) = in_helper[0].origin.as_ref().expect("the error is in the imported file");
    assert!(path.ends_with("helper.cor"), "{path:?}");
    assert_eq!(&source[in_helper[0].span.start..in_helper[0].span.end], "x");
}

#[test]
fn a_name_every_path_binds_compiles() {
    let main = "agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    else:
        return 0
    return x

agent main() -> Int:
    return pick(true)
";
    assert!(compile(&[], main).is_ok());
}
