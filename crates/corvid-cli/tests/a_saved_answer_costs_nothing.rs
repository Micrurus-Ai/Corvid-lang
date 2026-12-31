//! A `cacheable` prompt's repeated call is answered from its saved answer.
//! No model is asked, so nothing is spent.
//!
//! `corvid run` charged the saved answer by its size, so a run within its
//! `@budget` stopped where the built program went on. A replay charged it on
//! both, and could stop where the run it repeats had not.
//!
//! In the program below one call fits the budget and two do not, and the
//! same question is asked three times.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// The model has a price; the mock reports no tokens, so a call is charged
/// by its size, about four cents.
const PROGRAM: &str = r#"model known:
    provider: openai
    name: "known-1"
    input_cost_per_million: $1000
    output_cost_per_million: $1000

prompt classify(ticket: String) -> String:
    route:
        _ -> known
    cacheable: CACHED
    """Classify {ticket}."""

@budget($0.06)
agent main() -> String:
    said = ""
    for _ in range(0, 3):
        said = said + classify("refund please")
    return said
"#;

fn command(program: impl AsRef<std::ffi::OsStr>, project: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(project).stdin(Stdio::null()).env("CORVID_TEST_MOCK_LLM", "1").env("CORVID_TEST_MOCK_LLM_RESPONSE", "billing");
    for key in ["CORVID_CONFIG", "CORVID_MODEL", "CORVID_ANSWERS", "CORVID_TRACE_PATH", "OPENAI_API_KEY", "ANTHROPIC_API_KEY"] {
        command.env_remove(key);
    }
    command
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn traces(project: &Path) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(project.join("target/trace")) else { return Vec::new() };
    files.flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|end| end == "jsonl")).collect()
}

#[test]
fn a_saved_answer_is_not_charged_on_either_engine_nor_in_a_replay() {
    for engine in ["interp", "native"] {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path();
        let corvid = env!("CARGO_BIN_EXE_corvid");
        let run = |cached: &str| {
            std::fs::write(project.join("main.cor"), PROGRAM.replace("CACHED", cached)).unwrap();
            command(corvid, project).args(["run", "--target", engine, "main.cor"]).output().unwrap()
        };
        // Asked each time, the second call passes the budget, so the budget
        // is one that three charges cannot fit.
        let asked = run("false");
        assert!(!asked.status.success() && said(&asked).contains("budget"), "{engine}, asked each time: {}", said(&asked));
        for trace in traces(project) {
            std::fs::remove_file(trace).unwrap();
        }

        let saved = run("true");
        assert!(saved.status.success() && said(&saved).contains("billingbillingbilling"), "{engine}, from the saved answer: {}", said(&saved));

        // The run's own recording stays within the budget too.
        let recorded = traces(project);
        assert_eq!(recorded.len(), 1, "{engine}: {recorded:?}");
        let replayed = command(corvid, project).arg("replay").arg(&recorded[0]).args(["--source", "main.cor"]).output().unwrap();
        assert!(replayed.status.success(), "{engine}, replayed: {}", said(&replayed));
    }
}
