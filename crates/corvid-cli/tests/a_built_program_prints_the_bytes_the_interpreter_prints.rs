//! A built program writes the bytes the interpreter writes, on every
//! platform: a line ends with `\n`, and a `\n` inside the program's own
//! text stays `\n`.
//!
//! On Windows a built program once wrote `\r\n` for each of them. Its
//! print helpers are C, and the C library opens standard output and
//! standard error in text mode there, which expands every `\n`; the
//! interpreter is Rust and writes what it is given. Eight tests that
//! compare the two engines byte for byte failed on Windows for it
//! (#1537). The runtime now puts both in binary mode before anything is
//! written.

use std::path::Path;
use std::process::{Command, Output};

/// Text with line endings of its own, so a translation inside the text is
/// seen, not only one at its end.
const LINES: &str = "agent main() -> String:\n    return \"first\\nsecond\\n\\nlast\"\n";

/// A number is printed by another of the runtime's helpers than text is.
const NUMBER: &str = "agent main() -> Int:\n    return 42\n";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// What `source` writes to standard output on the interpreter, as a built
/// program, and under `corvid run --target native`; and what the built
/// program writes to standard error when asked to count its allocations,
/// which its C half writes.
fn printed(source: &str) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();

    let interpreted = corvid(dir.path(), &["run", "--target", "interp", "main.cor"]);
    assert!(interpreted.status.success(), "{}", said(&interpreted));

    let build = corvid(dir.path(), &["build", "main.cor"]);
    assert!(build.status.success(), "the program builds: {}", said(&build));
    let binary = dir.path().join("target/bin").join(if cfg!(windows) { "main.exe" } else { "main" });
    let built = Command::new(&binary).current_dir(dir.path()).env("CORVID_DEBUG_ALLOC", "1").output().unwrap();
    assert!(built.status.success(), "{}", said(&built));

    let native = corvid(dir.path(), &["run", "--target", "native", "main.cor"]);
    assert!(native.status.success(), "{}", said(&native));

    (interpreted.stdout, built.stdout, native.stdout, built.stderr)
}

#[test]
fn a_built_program_prints_the_bytes_the_interpreter_prints() {
    let (interpreted, built, native, _) = printed(LINES);
    assert_eq!(String::from_utf8_lossy(&interpreted), "first\nsecond\n\nlast\n");
    assert_eq!(String::from_utf8_lossy(&built), String::from_utf8_lossy(&interpreted), "the built program");
    assert_eq!(String::from_utf8_lossy(&native), String::from_utf8_lossy(&interpreted), "corvid run --target native");

    let (interpreted, built, native, _) = printed(NUMBER);
    assert_eq!(String::from_utf8_lossy(&interpreted), "42\n");
    assert_eq!(String::from_utf8_lossy(&built), String::from_utf8_lossy(&interpreted), "the built program");
    assert_eq!(String::from_utf8_lossy(&native), String::from_utf8_lossy(&interpreted), "corvid run --target native");
}

#[test]
fn a_built_program_ends_a_line_of_standard_error_as_it_wrote_it() {
    let (_, _, _, errors) = printed(NUMBER);
    let errors = String::from_utf8_lossy(&errors);
    assert!(errors.contains("ALLOCS="), "the allocation counts were asked for: {errors:?}");
    assert!(!errors.contains('\r'), "no line of it ends with a carriage return: {errors:?}");
}
