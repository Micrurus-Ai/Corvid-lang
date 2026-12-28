//! The root file and an imported module both declare an agent `nightly`
//! (readiness item 623). An error inside either is shown in the file that
//! agent is written in, on the interpreter and as a built program alike.
//!
//! The file of an imported agent was once kept by the agent's name, so the
//! root file's `nightly` was taken for the module's, and its spans were
//! read in the module's text: an error was shown at whatever line of the
//! module the offset fell on, or with no place when the module was the
//! shorter file, as here. A built program left the line out of an
//! arithmetic error too.
//!
//! The same mistake hid the root file's `main` when an imported module had
//! a `main` of its own: `corvid run` said the program had no `main`.

use std::path::Path;
use std::process::{Command, Output, Stdio};

// The root file's `nightly` divides on line 7 and asks its prompt on line 8.
const MAIN: &str = r#"import "./counting" use nightly as overnight

prompt summarize(share: Int) -> String:
    """Summarize {share}"""

agent nightly(by: Int) -> String:
    share = 100 / by
    return summarize(share)

agent main(which: Int) -> String:
    if which == 1:
        return nightly(0)
    if which == 2:
        return nightly(1)
    if which == 3:
        return overnight(0)
    return overnight(1)
"#;

// The module's `nightly` takes a remainder on line 5 and asks its prompt on
// line 6.
const COUNTING: &str = r#"prompt tally(share: Int) -> String:
    """Tally {share}"""

public agent nightly(by: Int) -> String:
    share = 7 % by
    return tally(share)
"#;

fn project(main: &str, counting: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("corvid.toml"), "").unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("main.cor"), main).unwrap();
    std::fs::write(project.path().join("src").join("counting.cor"), counting).unwrap();
    project
}

fn run(project: &Path, target: &str, argument: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target, argument])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env_remove("CORVID_MODEL")
        .env_remove("CORVID_ANSWERS")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// The lines a person reads on stderr, without the notice a native run
/// prints while it builds its binary.
fn lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stderr).lines().filter(|line| !line.starts_with('↻')).map(str::to_string).collect()
}

/// A prompt that cannot be asked is shown at its call, in the file of the
/// agent that calls it, in the same lines on both engines.
#[test]
fn a_failed_call_is_shown_in_the_file_of_its_own_agent_on_both_engines() {
    let project = project(MAIN, COUNTING);
    for (which, place, line) in [("2", " --> src/main.cor:8:12", "8 |     return summarize(share)"), ("4", " --> src/counting.cor:6:12", "6 |     return tally(share)")] {
        let (said, built) = (lines(&run(project.path(), "interpreter", which)), lines(&run(project.path(), "native", which)));
        assert!(said[0].starts_with("error: no model is named"), "case {which}: {said:#?}");
        assert_eq!(said.get(1).map(String::as_str), Some(place), "case {which}, on the interpreter: {said:#?}");
        assert_eq!(said.get(3).map(String::as_str), Some(line), "case {which}, on the interpreter: {said:#?}");
        assert_eq!(said, built, "case {which}: both engines show the failure in the same lines");
    }
}

/// An arithmetic error is placed in the file of the agent it is in. The
/// interpreter shows the file and line of either agent. A built program
/// names the line of an agent of the root file, and names no line for an
/// imported agent: never a line of the wrong file.
#[test]
fn an_arithmetic_error_is_placed_in_the_file_of_its_own_agent_on_both_engines() {
    let project = project(MAIN, COUNTING);

    let (said, built) = (lines(&run(project.path(), "interpreter", "1")), lines(&run(project.path(), "native", "1")));
    assert_eq!(said[..2], ["error: arithmetic error: division by zero", " --> src/main.cor:7:13"], "the root file's agent, on the interpreter: {said:#?}");
    assert_eq!(said.get(3).map(String::as_str), Some("7 |     share = 100 / by"), "{said:#?}");
    assert_eq!(built, ["corvid: runtime error: division by zero, at line 7"], "the root file's agent, as a built program");

    let (said, built) = (lines(&run(project.path(), "interpreter", "3")), lines(&run(project.path(), "native", "3")));
    assert_eq!(said[..2], ["error: arithmetic error: modulo by zero", " --> src/counting.cor:5:13"], "the module's agent, on the interpreter: {said:#?}");
    assert_eq!(said.get(3).map(String::as_str), Some("5 |     share = 7 % by"), "{said:#?}");
    assert_eq!(built, ["corvid: runtime error: modulo by zero"], "the module's agent, as a built program");
}

/// A program starts with its own `main`, though a module it imports has a
/// `main` too, and the arguments on the command line are read for that
/// `main`: the module's takes none.
#[test]
fn a_program_starts_with_its_own_main_when_a_module_has_one_too() {
    let counting = "public agent count() -> String:\n    return \"counted\"\n\nagent main() -> String:\n    return \"module\"\n";
    let plain = "import \"./counting\" use count\n\nagent main() -> String:\n    return \"root \" + count()\n";
    let with_argument = "import \"./counting\" use count\n\nagent main(label: String) -> String:\n    return \"root \" + label + \" \" + count()\n";
    for (main, argument, printed) in [(plain, None, "root counted"), (with_argument, Some("night"), "root night counted")] {
        let project = project(main, counting);
        for target in ["interpreter", "native"] {
            let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
                .current_dir(project.path())
                .args(["run", "src/main.cor", "--target", target])
                .args(argument)
                .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(output.status.success(), "{target}, {argument:?}: {:#?}", lines(&output));
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), printed, "{target}, {argument:?}: {:#?}", lines(&output));
        }
    }
}
