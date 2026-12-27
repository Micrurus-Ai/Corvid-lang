//! A `schedule` line's target is checked as the call each run makes: found
//! where a call's callee is found, in this file or in the module a `use`
//! name (or a `use ... as` name) brings it from, and its arguments checked
//! against the agent's parameters. A target that names nothing is refused
//! as any unknown name is (`E0301`), and one that names something other
//! than an agent is `E0284`, since each run is a job and a job runs an
//! agent. Before, all of these were accepted, and the runner learned of
//! them only when a job fired.

use corvid_driver::{compile_to_ir_with_config_at_path, Diagnostic};
use std::path::Path;

fn diagnostics(dir: &Path, main: &str) -> Vec<Diagnostic> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).expect("write module");
    }
    dir
}

/// The diagnostics with `code` in the importing file, each as its message
/// and the text its span covers there.
fn here(found: &[Diagnostic], main: &str, code: &str) -> Vec<(String, String)> {
    found
        .iter()
        .filter(|d| d.code == code && d.origin.is_none())
        .map(|d| (d.message.clone(), main[d.span.start..d.span.end].to_string()))
        .collect()
}

fn schedule(call: &str) -> String {
    format!("schedule \"0 2 * * *\" zone \"UTC\" -> {call}:\n    missed: skip\n    retries: 0\n")
}

const COUNTING: &str = "public agent nightly(n: Int) -> Int:
    return n + 1

public tool send_report(id: String) -> String
";

#[test]
fn a_schedule_of_a_name_declared_nowhere_is_refused_with_the_nearest_agent() {
    let dir = project(&[]);
    let main = format!("agent nightly() -> Int:\n    return 1\n\n{}", schedule("nightyl()"));
    let found = diagnostics(dir.path(), &main);
    let refused: Vec<&Diagnostic> = found.iter().filter(|d| d.code == "E0301").collect();
    assert_eq!(refused.len(), 1, "{found:#?}");
    assert_eq!(&main[refused[0].span.start..refused[0].span.end], "nightyl");
    assert_eq!(refused[0].hint.as_deref(), Some("did you mean `nightly`?"), "{found:#?}");
}

#[test]
fn a_schedule_of_a_tool_is_refused() {
    let dir = project(&[]);
    let main = format!("tool send_report(id: String) -> String\n\n{}", schedule("send_report(\"r-1\")"));
    let found = diagnostics(dir.path(), &main);
    assert_eq!(
        here(&found, &main, "E0284"),
        [("a schedule runs an agent, and `send_report` is a tool".to_string(), "send_report".to_string())],
        "{found:#?}"
    );
}

#[test]
fn a_schedule_of_a_tool_imported_with_use_is_refused() {
    let dir = project(&[("counting.cor", COUNTING)]);
    let main = format!("import \"./counting\" use send_report\n\n{}", schedule("send_report(\"r-1\")"));
    let found = diagnostics(dir.path(), &main);
    assert_eq!(
        here(&found, &main, "E0284"),
        [("a schedule runs an agent, and `send_report` is a tool imported with `use`".to_string(), "send_report".to_string())],
        "{found:#?}"
    );
}

#[test]
fn a_schedule_whose_arguments_do_not_fit_its_agent_is_refused() {
    let dir = project(&[]);
    let main = format!("agent nightly(n: Int) -> Int:\n    return n\n\n{}", schedule("nightly(\"seven\")"));
    let found = diagnostics(dir.path(), &main);
    let mismatched = here(&found, &main, "E0208");
    assert_eq!(mismatched.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["\"seven\""], "{found:#?}");
}

#[test]
fn a_schedule_whose_arguments_do_not_fit_an_imported_agent_is_refused() {
    let dir = project(&[("counting.cor", COUNTING)]);
    let main = format!("import \"./counting\" use nightly as overnight\n\n{}", schedule("overnight(1, 2)"));
    let found = diagnostics(dir.path(), &main);
    let refused: Vec<String> = here(&found, &main, "E0201").into_iter().map(|(message, _)| message).collect();
    // Named as the file wrote it (readiness item 537).
    assert_eq!(refused, ["wrong number of arguments to `overnight`: expected 1, got 2"], "{found:#?}");
}

#[test]
fn a_schedule_of_an_agent_imported_under_another_name_checks() {
    let dir = project(&[("counting.cor", COUNTING)]);
    let main = format!("import \"./counting\" use nightly as overnight\n\n{}", schedule("overnight(1)"));
    let found = diagnostics(dir.path(), &main);
    assert!(found.is_empty(), "{found:#?}");
}
