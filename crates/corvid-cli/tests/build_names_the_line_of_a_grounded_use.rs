//! A grounded value used in a way native code does not build yet is
//! refused by `corvid build` with the agent and the line it is written on,
//! as every other refusal is.

use std::path::Path;
use std::process::Command;

fn corvid(dir: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().expect("run corvid");
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    (output.status.success(), text)
}

#[test]
fn a_list_of_grounded_numbers_mapped_is_refused_at_its_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("main.cor"),
        "tool grounded_echo(s: String) -> Grounded<Int>\n\nagent main() -> Int:\n    g = grounded_echo(\"4\")\n    items = [g, g]\n    if true:\n        items.map(n -> n)\n    return 0\n",
    )
    .expect("write");
    let (ok, text) = corvid(dir.path(), &["build", "main.cor"]);
    assert!(!ok, "the program is refused: {text}");
    assert!(text.contains("a grounded number inside `(Grounded<Int>) -> Grounded<Int>`"), "the refusal names the use: {text}");
    assert!(text.contains("(in `main`, line 7)"), "the refusal names the agent and the line: {text}");
}
