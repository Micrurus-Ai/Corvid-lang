//! A mock of an imported name that a mock cannot replace says what a mock
//! can replace, and a mock through a module imported whole says it is not
//! built yet and what works (market readiness, item 10a). What the
//! message says to write runs.

use corvid_driver::{run_tests_at_path, CorvidTestReport, Runtime};

const AI: &str = "public tool lookup(id: String) -> String

public agent describe(id: String) -> String:
    return lookup(id)
";

async fn run(main: &str) -> CorvidTestReport {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("ai.cor"), AI).expect("write ai.cor");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).expect("write main.cor");
    run_tests_at_path(&path, &Runtime::builder().build()).await.expect("the file runs")
}

fn shown(report: &CorvidTestReport) -> Vec<String> {
    report.compile_diagnostics.iter().map(|d| format!("{} {} | {}", d.code, d.message, d.hint.clone().unwrap_or_default())).collect()
}

#[tokio::test]
async fn an_imported_agent_is_refused_with_what_a_mock_can_replace() {
    let report = run("import \"./ai\" use describe\n\nmock describe(id: String) -> String:\n    return \"x\"\n\ntest t:\n    assert describe(\"7\") == \"x\"\n").await;
    let shown = shown(&report);
    assert_eq!(shown.len(), 1, "{shown:#?}");
    assert!(
        shown[0].starts_with("E0916 a mock cannot replace `describe`: it is an agent imported with `use`, not a tool or a prompt; a test runs an agent as written, so mock the tools and prompts it calls | a mock replaces a tool or a prompt"),
        "{shown:#?}"
    );
}

#[tokio::test]
async fn a_mock_through_a_whole_module_says_it_is_not_built() {
    let report = run("import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n").await;
    let shown = shown(&report);
    assert!(
        shown.iter().any(|line| line.starts_with("E0062 a mock cannot name `ai.lookup` yet: mocking a name inside a module imported whole is not built. Import the name with `use`, by adding `use lookup` to the line that imports `ai`")),
        "{shown:#?}"
    );
}

/// The way the message gives: the import keeps its name and adds
/// `use lookup`, and the mock answers the call made inside the module.
#[tokio::test]
async fn the_way_the_message_gives_runs() {
    let report = run("import \"./ai\" as ai use lookup\n\nmock lookup(id: String) -> String:\n    return \"doc \" + id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n").await;
    assert!(report.compile_diagnostics.is_empty(), "{:#?}", shown(&report));
    assert_eq!(report.tests.len(), 1, "{report:?}");
    assert!(report.tests[0].passed(), "{report:?}");
}
