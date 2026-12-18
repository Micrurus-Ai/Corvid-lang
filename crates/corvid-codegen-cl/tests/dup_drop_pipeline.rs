//! The ownership pass end to end: lowering runs it between building the
//! IR and generating code, Cranelift accepts what it writes, and the
//! built program links, runs, exits cleanly and lets go of every value
//! it made. The pass itself is unit-tested in `src/dup_drop.rs`.

use corvid_codegen_cl::build_native_to_disk;
use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_syntax::{lex, parse_file};
use corvid_types::typecheck;
use std::path::PathBuf;
use std::process::Command;

fn test_tools_lib_path() -> PathBuf {
    corvid_test_paths::linked_test_tools_staticlib()
}

fn ir_of(src: &str) -> corvid_ir::IrFile {
    let tokens = lex(src).expect("lex");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse: {perr:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve: {:?}", resolved.errors);
    let checked = typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "typecheck: {:?}", checked.errors);
    lower(&file, &resolved, &checked)
}

#[derive(Debug, PartialEq, Eq)]
struct Counts {
    allocs: i64,
    releases: i64,
}

fn parse_counts(stderr: &str) -> Counts {
    fn pick(s: &str, key: &str) -> i64 {
        s.lines()
            .find_map(|l| l.strip_prefix(key).and_then(|r| r.trim().parse().ok()))
            .unwrap_or_else(|| panic!("missing `{key}N` in stderr:\n{s}"))
    }
    Counts {
        allocs: pick(stderr, "ALLOCS="),
        releases: pick(stderr, "RELEASES="),
    }
}

/// Compile and run `src`, returning the alloc/release counts from the
/// CORVID_DEBUG_ALLOC trace. Asserts the program compiles, links, exits
/// with status 0 and releases everything it allocated.
#[track_caller]
fn compile_run(src: &str) -> Counts {
    compile_run_with_output(src).0
}

/// [`compile_run`], also returning what the program printed.
#[track_caller]
fn compile_run_with_output(src: &str) -> (Counts, String) {
    let ir = ir_of(src);
    let tmp = tempfile::tempdir().expect("tempdir");
    let bin_path = tmp.path().join("prog");
    let produced = build_native_to_disk(
        &ir,
        "corvid_6c_hook",
        &bin_path,
        &[test_tools_lib_path().as_path()],
    )
    .expect("compile + link");

    let output = Command::new(&produced)
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("run compiled binary");
    assert!(
        output.status.success(),
        "binary exited non-zero: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let c = parse_counts(&stderr);
    assert_eq!(
        c.allocs, c.releases,
        "leak: {c:?}"
    );
    (c, String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A program with no counted values allocates nothing.
#[test]
fn a_program_with_no_counted_values_allocates_nothing() {
    let src = r#"
agent main() -> Int:
    return 42
"#;
    assert_eq!(compile_run(src).allocs, 0);
}

/// A parameter handed straight back runs and lets go of everything.
#[test]
fn a_string_handed_straight_back_is_let_go() {
    let src = r#"
agent pass_through(s: String) -> String:
    return s

agent main() -> Int:
    x = pass_through("hi")
    return 0
"#;
    compile_run(src);
}

/// The same program built twice counts the same.
#[test]
fn a_build_counts_the_same_each_time() {
    let src = r#"
agent main() -> Int:
    s = "hello"
    return 0
"#;
    assert_eq!(compile_run(src), compile_run(src));
}

/// A loop that rebinds a counted local to a value built from its old
/// value keeps every update. The older ownership path once released the
/// old value before building the new one, so the new value read freed
/// memory; it showed once that memory was reused, as here, where later
/// reads of `subtotal` printed `3.30` instead of `16.05`.
#[test]
fn a_loop_rebinding_a_value_from_itself_keeps_every_update() {
    let src = r#"
type Line:
    name: String
    price: Decimal
    quantity: Int

agent main() -> String:
    lines = [Line("Coffee", 4.50, 2), Line("Bagel", 2.25, 3), Line("Napkin", 0.10, 3)]
    subtotal: Decimal = 0
    for line in lines:
        subtotal = subtotal + line.price * line.quantity
    tax = (subtotal * 0.0825).round_half_even(2)
    share = (subtotal / 3).round_half_even(2)
    return subtotal.to_string() + " + " + tax.to_string() + " tax, " + share.to_string() + " each"
"#;
    let (_, stdout) = compile_run_with_output(src);
    assert_eq!(stdout.trim(), "16.05 + 1.32 tax, 5.35 each");
}
