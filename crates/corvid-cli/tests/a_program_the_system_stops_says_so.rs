//! A built program the operating system stops is said to have been
//! stopped, and how: `corvid run` never fails without a word.
//!
//! A program whose stack runs out is ended by the operating system and
//! writes nothing itself. On Windows a built server's table write ended
//! that way, its log line had an empty `error`, and `corvid run` of such a
//! program printed nothing at all (#1546). Whoever started the program now
//! says how it ended (`corvid_runtime::process_end`).

use std::process::Command;

/// The stack the test's program is given, in kilobytes: the 8 MB a built
/// program has on Windows by its link (`MAIN_STACK_BYTES` in
/// `corvid-codegen-cl`'s `link.rs`), and the usual default elsewhere.
const STACK_KB: u64 = 8192;

/// A function that calls itself 9,000 deep, under the 10,000 a built
/// program allows, and keeps 200 numbers across each call. Measured on
/// Linux, it runs with 16 MB of stack and is stopped with 12 MB, so it
/// needs well over the [`STACK_KB`] the test gives it.
fn needs_more_stack_than_it_is_given() -> String {
    let kept: Vec<String> = (1..=200).map(|i| format!("k{i}")).collect();
    let mut source = String::from("agent deeper(n: Int) -> Int:\n");
    for (i, name) in kept.iter().enumerate() {
        source.push_str(&format!("    {name} = n + {i}\n"));
    }
    source.push_str("    if n > 9000:\n        return 0\n    total = deeper(n + 1)\n");
    // One addition a line: each kept number is used after the call.
    for name in &kept {
        source.push_str(&format!("    total = total + {name}\n"));
    }
    source.push_str("    return total\n\nagent main() -> Int:\n    return deeper(0)\n");
    source
}

/// `corvid run --target native main.cor`, started so that the program it
/// runs has at most [`STACK_KB`] of stack, whatever the machine gives by
/// default.
///
/// On Linux and macOS a main thread's stack is a limit the starting
/// process hands down, and it differs by machine: a developer's shell
/// gives 8 MB, and a CI runner gave enough for this program to finish. So
/// the command is started through a shell that sets the limit, says on
/// standard error what the limit then is, and becomes `corvid`; the test
/// reads that line and fails if the limit did not take. A limit already
/// below [`STACK_KB`] is left as it is.
#[cfg(unix)]
fn corvid_run_with_a_bounded_stack(dir: &std::path::Path) -> std::process::Output {
    let script = format!("ulimit -s {STACK_KB} 2>/dev/null; echo \"stack limit: $(ulimit -s)\" >&2; exec \"$0\" \"$@\"");
    let ran = Command::new("sh").arg("-c").arg(script).arg(env!("CARGO_BIN_EXE_corvid")).args(["run", "--target", "native", "main.cor"]).current_dir(dir).output().unwrap();
    let errors = String::from_utf8_lossy(&ran.stderr);
    let limit = errors.lines().find_map(|line| line.strip_prefix("stack limit: ")).unwrap_or_else(|| panic!("the shell did not say its stack limit: {errors:?}"));
    let bounded = limit.trim().parse::<u64>().is_ok_and(|kb| kb <= STACK_KB);
    assert!(bounded, "the program's stack could not be held to {STACK_KB} KB (the limit is {limit}), so this machine cannot show a stack running out");
    ran
}

/// On Windows the stack is written into the built program by its link,
/// [`STACK_KB`] on every machine, so there is nothing to set.
#[cfg(not(unix))]
fn corvid_run_with_a_bounded_stack(dir: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "--target", "native", "main.cor"]).current_dir(dir).output().unwrap()
}

#[test]
fn corvid_run_says_how_a_native_program_the_system_stopped_ended() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), needs_more_stack_than_it_is_given()).unwrap();
    let ran = corvid_run_with_a_bounded_stack(dir.path());
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert!(!ran.status.success(), "a program whose stack ran out does not succeed: {errors}");
    let line = errors.lines().find(|line| line.starts_with("error: the program ")).unwrap_or_else(|| panic!("no line says how the program ended: {errors:?}"));
    assert!(line.contains("stack ran out"), "{line}");
}
