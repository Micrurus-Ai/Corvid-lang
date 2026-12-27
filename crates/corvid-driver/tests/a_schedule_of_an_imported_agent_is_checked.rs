//! A `schedule` line whose agent comes from another module, by a `use`
//! name, is followed into that module as a schedule of an agent in the same
//! file is: a job that can reach a question to a person is refused (`E0747`)
//! naming the way there, and a job that can reach a dangerous tool without
//! an approval is named (`E0110`) at the schedule's target. An imported
//! agent that does neither still checks.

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

/// The diagnostics with `code` in the importing file (no origin), each as
/// its message and the text its span covers there.
fn here(found: &[Diagnostic], main: &str, code: &str) -> Vec<(String, String)> {
    found
        .iter()
        .filter(|d| d.code == code && d.origin.is_none())
        .map(|d| (d.message.clone(), main[d.span.start..d.span.end].to_string()))
        .collect()
}

const JOB: &str = "a job has no person waiting on it";

/// The agent the job runs asks through another agent of its module.
const COUNTING: &str = "agent count() -> Int:
    return ask(\"How many?\", Int)

public agent nightly() -> Int:
    return count()
";

#[test]
fn the_same_job_in_one_file_is_refused() {
    let dir = project(&[]);
    let main = format!("{COUNTING}\nschedule \"0 2 * * *\" zone \"UTC\" -> nightly():\n    missed: skip\n    retries: 0\n");
    let found = diagnostics(dir.path(), &main);
    assert_eq!(
        here(&found, &main, "E0747"),
        [(format!("the scheduled job `nightly` asks a person at the terminal (`nightly` → `count` → `ask`), and no one can answer: {JOB}"), "nightly".to_string())],
        "{found:#?}"
    );
}

#[test]
fn a_job_running_an_imported_agent_that_asks_is_refused_naming_the_way() {
    let dir = project(&[("counting.cor", COUNTING)]);
    let main = "import \"./counting\" use nightly

schedule \"0 2 * * *\" zone \"UTC\" -> nightly():
    missed: skip
    retries: 0
";
    let found = diagnostics(dir.path(), main);
    assert_eq!(
        here(&found, main, "E0747"),
        [(format!("the scheduled job `nightly` asks a person at the terminal (`nightly` → `count` → `ask`), and no one can answer: {JOB}"), "nightly".to_string())],
        "{found:#?}"
    );
}

const REFUNDS: &str = "public type Receipt:
    id: String

public tool issue_refund(id: String) -> Receipt dangerous

public agent refund(id: String) -> Receipt:
    return issue_refund(id)
";

#[test]
fn a_job_running_an_imported_agent_that_reaches_a_dangerous_tool_is_named() {
    let dir = project(&[("refunds.cor", REFUNDS)]);
    let main = "import \"./refunds\" use refund

schedule \"0 2 * * *\" zone \"UTC\" -> refund(\"r-1\"):
    missed: skip
    retries: 0
";
    let found = diagnostics(dir.path(), main);
    let named: Vec<String> = here(&found, main, "E0110")
        .into_iter()
        .filter(|(message, _)| message.contains("schedule `0 2 * * *`"))
        .map(|(_, text)| text)
        .collect();
    assert_eq!(named, ["refund"], "{found:#?}");
    // The dangerous call itself is refused in its own module, as it is
    // whatever runs the agent.
    assert!(found.iter().any(|d| d.code == "E0101" && d.origin.is_some()), "{found:#?}");
}

#[test]
fn a_job_running_a_safe_imported_agent_checks() {
    let tally = "public agent tally(n: Int) -> Int:
    return n + 1
";
    let dir = project(&[("tally.cor", tally)]);
    let main = "import \"./tally\" use tally

schedule \"0 2 * * *\" zone \"UTC\" -> tally(3):
    missed: skip
    retries: 0
";
    let found = diagnostics(dir.path(), main);
    assert!(found.is_empty(), "{found:#?}");
}
