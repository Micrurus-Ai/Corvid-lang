//! A diagnostic at a call of something a file brought in under another
//! name (`import "./jobs" use nightly as overnight`) names it as the file
//! wrote it, `overnight`, and its hint says what that stands for: "the
//! agent `nightly` from `./jobs`". Before, the message named only
//! `nightly`, a name the reader's file never writes. A call written with
//! the module's own name keeps the message it always had.

use corvid_driver::{compile_to_ir_with_config_at_path, Diagnostic};

const JOBS: &str = "public agent nightly(n: Int) -> Int:
    return n + 1

public tool wipe(id: String) -> Int dangerous
";

/// The diagnostics `main` gets beside the module `jobs.cor`, with each
/// one's code, message, hint and the text its span covers in `main`.
fn diagnostics(main: &str) -> Vec<(&'static str, String, Option<String>, String)> {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("jobs.cor"), JOBS).expect("write module");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).expect("write main");
    let found: Vec<Diagnostic> = match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    };
    found
        .into_iter()
        .filter(|d| d.origin.is_none())
        .map(|d| (d.code, d.message.clone(), d.hint.clone(), main[d.span.start..d.span.end].to_string()))
        .collect()
}

fn with_code(found: &[(&'static str, String, Option<String>, String)], code: &str) -> Vec<(String, Option<String>)> {
    found.iter().filter(|d| d.0 == code).map(|d| (d.1.clone(), d.2.clone())).collect()
}

const STANDS_FOR: &str = "`overnight` is the agent `nightly` from `./jobs`";

#[test]
fn a_call_of_a_renamed_agent_with_the_wrong_number_of_arguments_names_what_was_written() {
    let main = "import \"./jobs\" use nightly as overnight

agent run_it() -> Int:
    return overnight(1, 2)
";
    let found = diagnostics(main);
    assert_eq!(
        with_code(&found, "E0201"),
        [(
            "wrong number of arguments to `overnight`: expected 1, got 2".to_string(),
            Some(format!("{STANDS_FOR}; `overnight` takes 1 argument")),
        )],
        "{found:#?}"
    );
}

#[test]
fn a_schedule_of_a_renamed_agent_with_the_wrong_number_of_arguments_names_what_was_written() {
    let main = "import \"./jobs\" use nightly as overnight

schedule \"0 2 * * *\" zone \"UTC\" -> overnight(1, 2):
    missed: skip
    retries: 0
";
    let found = diagnostics(main);
    assert_eq!(
        with_code(&found, "E0201"),
        [(
            "wrong number of arguments to `overnight`: expected 1, got 2".to_string(),
            Some(format!("{STANDS_FOR}; `overnight` takes 1 argument")),
        )],
        "{found:#?}"
    );
}

#[test]
fn a_wrong_argument_type_to_a_renamed_agent_names_what_was_written() {
    let main = "import \"./jobs\" use nightly as overnight

agent run_it() -> Int:
    return overnight(\"seven\")
";
    let found = diagnostics(main);
    let mismatched = with_code(&found, "E0208");
    assert_eq!(mismatched.len(), 1, "{found:#?}");
    assert!(
        mismatched[0].0.starts_with("type mismatch in argument 1 to `overnight`"),
        "{found:#?}"
    );
    assert!(mismatched[0].1.as_deref().is_some_and(|hint| hint.starts_with(STANDS_FOR)), "{found:#?}");
}

/// The approval a renamed tool needs is still labelled from its own name,
/// the label the running program checks, and the hint says why.
#[test]
fn a_renamed_dangerous_tool_called_without_approval_names_what_was_written() {
    let main = "import \"./jobs\" use wipe as erase

agent run_it() -> Int:
    return erase(\"r-1\")
";
    let found = diagnostics(main);
    assert_eq!(
        with_code(&found, "E0101"),
        [(
            "dangerous tool `erase` called without a prior `approve`".to_string(),
            Some(
                "`erase` is the tool `wipe` from `./jobs`; add `approve Wipe(arg1)` on the line before this call"
                    .to_string()
            ),
        )],
        "{found:#?}"
    );
}

#[test]
fn a_call_written_with_the_module_s_own_name_keeps_its_message() {
    let main = "import \"./jobs\" use nightly

agent run_it() -> Int:
    return nightly(1, 2)

schedule \"0 2 * * *\" zone \"UTC\" -> nightly(1, 2):
    missed: skip
    retries: 0
";
    let found = diagnostics(main);
    let plain = (
        "wrong number of arguments to `nightly`: expected 1, got 2".to_string(),
        Some("`nightly` takes 1 argument".to_string()),
    );
    assert_eq!(with_code(&found, "E0201"), [plain.clone(), plain], "{found:#?}");
}

/// A call inside the arguments of a renamed call keeps its own wording:
/// only what names the renamed callee says what it stands for.
#[test]
fn a_call_inside_the_arguments_of_a_renamed_call_keeps_its_own_message() {
    let main = "import \"./jobs\" use nightly as overnight

agent count(n: Int) -> Int:
    return n

agent run_it() -> Int:
    return overnight(count(1, 2))
";
    let found = diagnostics(main);
    assert_eq!(
        with_code(&found, "E0201"),
        [(
            "wrong number of arguments to `count`: expected 1, got 2".to_string(),
            Some("`count` takes 1 argument".to_string()),
        )],
        "{found:#?}"
    );
}
