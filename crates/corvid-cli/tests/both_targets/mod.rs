//! Running one program on the interpreter and as a built binary, for a
//! test that holds both to the same answer.

use std::process::Command;

/// Run `main` with `corvid run` on the interpreter and in native code:
/// both print `true`, and the built binary releases every value it
/// allocated (`CORVID_DEBUG_ALLOC`).
pub fn assert_both_targets_without_leaks(main: &std::path::Path) {
    for target in ["interp", "native"] {
        let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .args(["run", "--target", target]).arg(&main)
            .env("CORVID_DEBUG_ALLOC", "1").output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{target}: {stderr}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "true");
        if target == "native" {
            let count = |label: &str| stderr.lines().find_map(|line| line.strip_prefix(label))
                .unwrap().parse::<usize>().unwrap();
            assert!(count("ALLOCS=") > 0);
            assert_eq!(count("ALLOCS="), count("RELEASES="), "{stderr}");
        }
    }
}

