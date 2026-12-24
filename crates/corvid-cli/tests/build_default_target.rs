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

/// A query native code cannot run yet (`nearest`, whose ranking native
/// code does not run yet) is refused by the default build, which names the reason,
/// where the Python default used to write a partial translation.
#[test]
fn the_default_build_is_native_and_refuses_what_native_cannot_compile() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("main.cor"),
        "effect embedding_call:\n    cost: $0.00002\n\nmodel text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 2\n    effects: embedding_call\n\ndatabase notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\ntable Passage:\n    key id: String\n    meaning: Embedding<text_small>\n\nagent closest(question: String) -> List<Ranked<Passage>>:\n    return Passage.nearest(fn (p) -> p.meaning, text_small.embed(question)).take(2)\n\nagent main() -> Int:\n    return 1\n",
    )
    .expect("write");
    let (ok, text) = corvid(dir.path(), &["build", "main.cor"]);
    assert!(!ok, "a program native code cannot compile is refused: {text}");
    assert!(!dir.path().join("target").join("py").exists(), "no Python is written: {text}");
    assert!(!text.contains("built:"), "{text}");
    assert!(
        text.contains("program asks table `Passage` for `nearest`, which runs on the interpreter for now (`corvid run --target interp`): native code does not rank a `nearest` search yet (in `closest`, line 19)"),
        "the refusal names the query, the part not held, what runs it, and where: {text}"
    );
    assert!(text.contains("main.cor:19:12"), "the diagnostic points at the query: {text}");
}
