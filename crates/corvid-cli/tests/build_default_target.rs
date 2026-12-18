//! `corvid build` builds natively by default, and the retired Python
//! target says why it is gone. A program native code cannot compile yet
//! is refused by name, never translated in part.

use std::path::Path;
use std::process::Command;

fn corvid(dir: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().expect("run corvid");
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    (output.status.success(), text)
}

#[test]
fn the_python_target_is_retired_with_its_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), "agent main() -> Int:\n    return 1\n").expect("write");
    let (ok, text) = corvid(dir.path(), &["build", "main.cor", "--target", "python"]);
    assert!(!ok, "{text}");
    assert!(text.contains("the `python` build target was retired"), "{text}");
    assert!(text.contains("corvid build main.cor"), "the message names the native build: {text}");
    assert!(!dir.path().join("target").join("py").exists(), "nothing is written");
}

/// A query grouped by a key native maps cannot hold yet (a `Bool`) is
/// refused by the default build, which names the reason, where the Python
/// default used to write a partial translation.
#[test]
fn the_default_build_is_native_and_refuses_what_native_cannot_compile() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("main.cor"),
        "database library:\n    engine: sqlite\n    location: \"library.sqlite\"\n\ntable Shelf:\n    key shelf: Int\n    title: String\n    lent: Bool\n\nagent main() -> Map<Bool, Int>:\n    return Shelf.all().count_by(fn (s) -> s.lent)\n",
    )
    .expect("write");
    let (ok, text) = corvid(dir.path(), &["build", "main.cor"]);
    assert!(!ok, "a program native code cannot compile is refused: {text}");
    assert!(!dir.path().join("target").join("py").exists(), "no Python is written: {text}");
    assert!(!text.contains("built:"), "{text}");
    assert!(
        text.contains("a `Map<Bool, Int>` has `Bool` keys, and a built program's map keys are `String`, `Decimal`, `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale` or `Bytes` (in `main`, line 10)"),
        "the refusal names the map, the part not held, what is held, and where: {text}"
    );
    assert!(text.contains("main.cor:10:1"), "the diagnostic points at the agent that holds the map: {text}");
}
