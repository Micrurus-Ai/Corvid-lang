//! `corvid new --help` says that the name `board` makes the board
//! application. Found by a tester on 2026-12-16: the help listed
//! `<NAME>`, `--web` and `--with-python-tools`, and only the README
//! said what the name `board` does.

use std::process::Command;

fn help(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn new_help_says_what_the_name_board_makes() {
    let long = help(&["new", "--help"]);
    assert!(long.contains("corvid new board"), "{long}");
    assert!(long.contains("sign-in") && long.contains("assistant"), "the help says what the board is: {long}");
    // The short help names it beside the argument too.
    let short = help(&["new", "-h"]);
    assert!(short.contains("`board`"), "{short}");
}
