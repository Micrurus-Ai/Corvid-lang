//! A built program the operating system stops is said to have been
//! stopped, and how: `corvid run` never fails without a word.
//!
//! A program whose stack runs out is ended by the operating system and
//! writes nothing itself. On Windows a built server's table write ended
//! that way, its log line had an empty `error`, and `corvid run` of such a
//! program printed nothing at all (#1546). Whoever started the program now
//! says how it ended (`corvid_runtime::process_end`).

use std::process::Command;

/// A function that calls itself 9,000 deep, under the 10,000 a built
/// program allows, and keeps 200 numbers across each call: more stack than
/// any platform gives a main thread.
fn needs_more_stack_than_there_is() -> String {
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

#[test]
fn corvid_run_says_how_a_native_program_the_system_stopped_ended() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), needs_more_stack_than_there_is()).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "--target", "native", "main.cor"]).current_dir(dir.path()).output().unwrap();
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert!(!ran.status.success(), "a program whose stack ran out does not succeed: {errors}");
    let line = errors.lines().find(|line| line.starts_with("error: the program ")).unwrap_or_else(|| panic!("no line says how the program ended: {errors:?}"));
    assert!(line.contains("stack ran out"), "{line}");
}
