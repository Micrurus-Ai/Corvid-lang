//! Every project `corvid new` makes is already formatted, so running
//! `corvid fmt` on a new project changes nothing. Found by a tester on
//! 2026-12-16: formatting the board they had just been given rewrote it.

use std::process::Command;

fn corvid(dir: &std::path::Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_new_project_needs_no_formatting() {
    for (name, flags) in [("board", &[][..]), ("plain", &[][..]), ("site", &["--web"][..])] {
        let tmp = tempfile::tempdir().unwrap();
        let mut new = vec!["new", name];
        new.extend_from_slice(flags);
        let (ok, said) = corvid(tmp.path(), &new);
        assert!(ok, "{said}");
        let (ok, said) = corvid(&tmp.path().join(name), &["fmt", "--check"]);
        assert!(ok, "`corvid new {name}` makes a project `corvid fmt` would rewrite: {said}");
    }
}

#[test]
fn the_help_says_fmt_rewrites_and_how_to_only_check() {
    let (_, help) = corvid(std::path::Path::new("."), &["fmt", "--help"]);
    assert!(help.contains("rewriting them in place"), "{help}");
    assert!(help.contains("--check") && help.contains("change nothing"), "{help}");
}
