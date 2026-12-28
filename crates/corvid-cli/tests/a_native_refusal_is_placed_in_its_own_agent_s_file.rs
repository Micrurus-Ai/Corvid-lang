//! The root file and an imported module both declare an agent `nightly`,
//! and one of the two holds something native code does not build yet. The
//! build's refusal names the agent and the line in the file that agent is
//! written in.
//!
//! A refusal once named its agent by name only, so when two files each
//! declared an agent of that name it could not tell which file the line
//! was in, and gave no line at all. It holds the agent by id now, as a run
//! error does.

use std::path::Path;
use std::process::{Command, Output, Stdio};

// The module's `nightly` reads a confidence on line 5, which a built
// program cannot do yet.
const REFUSED_IN_THE_MODULE: (&str, &str) = (
    r#"import "./counting" use nightly as overnight

agent nightly(by: Int) -> Int:
    return by + 1

agent main() -> Float:
    return overnight(nightly(1))
"#,
    r#"prompt tally(share: Int) -> String:
    """Tally {share}"""

public agent nightly(by: Int) -> Float:
    sure = tally(by).confidence()
    return sure
"#,
);

// The root file's `nightly` reads a confidence on line 7; the module's
// builds.
const REFUSED_IN_THE_ROOT: (&str, &str) = (
    r#"import "./counting" use nightly as overnight

prompt tally(share: Int) -> String:
    """Tally {share}"""

agent nightly(by: Int) -> Float:
    sure = tally(by).confidence()
    return sure

agent main() -> Float:
    return nightly(overnight(1))
"#,
    r#"public agent nightly(by: Int) -> Int:
    return by + 1
"#,
);

// The module's `nightly` reads a confidence in a `match` arm on line 6.
// The arm can fail and does more than call, so the compiler lifts it into
// an agent of its own; the refusal is still the author's `nightly`'s.
const REFUSED_IN_A_LIFTED_ARM: (&str, &str) = (
    r#"import "./counting" use nightly as overnight

agent nightly(by: Int) -> Int:
    return by + 1

agent main() -> Float:
    counted = nightly(1)
    return overnight(Some("a"))
"#,
    r#"prompt tally(share: String) -> String:
    """Tally {share}"""

public agent nightly(name: Option<String>) -> Float:
    return match name:
        Some(n) -> tally(n).confidence() + 1.0
        None -> 0.0
"#,
);

fn project((main, counting): (&str, &str)) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("corvid.toml"), "").unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("main.cor"), main).unwrap();
    std::fs::write(project.path().join("src").join("counting.cor"), counting).unwrap();
    project
}

fn build(project: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["build", "src/main.cor", "--target", "native"])
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn a_refusal_in_a_module_s_agent_names_the_module_s_line() {
    let project = project(REFUSED_IN_THE_MODULE);
    let output = build(project.path());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the build is refused: {said}");
    assert!(said.contains("(in `nightly`, counting.cor line 5)"), "the refusal is placed in the module: {said}");
}

#[test]
fn a_refusal_in_the_root_file_s_agent_names_the_root_file_s_line() {
    let project = project(REFUSED_IN_THE_ROOT);
    let output = build(project.path());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the build is refused: {said}");
    assert!(said.contains("(in `nightly`, line 7)"), "the refusal is placed in the root file: {said}");
}

#[test]
fn a_refusal_in_an_arm_the_compiler_lifted_names_its_author_s_agent_and_file() {
    let project = project(REFUSED_IN_A_LIFTED_ARM);
    let output = build(project.path());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the build is refused: {said}");
    assert!(said.contains("(in `nightly`, counting.cor line 6)"), "the refusal is placed in the module: {said}");
}
