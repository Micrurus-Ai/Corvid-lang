//! What a mock can replace, run through `corvid test` (market readiness,
//! item 10a). A mock of an imported name that a mock cannot replace says
//! what a mock can replace. A mock names its target the way a call does:
//! `mock lookup(...)` after `use lookup`, `mock ai.lookup(...)` after
//! `as ai`, and the two spellings give the same result.

use corvid_driver::{run_tests_at_path, CorvidTestReport, Runtime};

const AI: &str = "public tool lookup(id: String) -> String

public prompt summarize(text: String) -> String:
    \"\"\"Summarize {text}\"\"\"

public agent describe(id: String) -> String:
    return lookup(id)
";

/// A second module with a tool of the same name, so the two are mocked
/// side by side.
const SEARCH: &str = "public tool lookup(id: String) -> String

public agent find(id: String) -> String:
    return lookup(id)
";

async fn run(main: &str) -> CorvidTestReport {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("ai.cor"), AI).expect("write ai.cor");
    std::fs::write(dir.path().join("search.cor"), SEARCH).expect("write search.cor");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).expect("write main.cor");
    run_tests_at_path(&path, &Runtime::builder().build()).await.expect("the file runs")
}

fn shown(report: &CorvidTestReport) -> Vec<String> {
    report.compile_diagnostics.iter().map(|d| format!("{} {} | {}", d.code, d.message, d.hint.clone().unwrap_or_default())).collect()
}

/// Every test of the file ran and passed, with nothing refused.
fn all_passed(report: &CorvidTestReport, count: usize) {
    assert!(report.compile_diagnostics.is_empty(), "{:#?}", shown(report));
    assert_eq!(report.tests.len(), count, "{report:?}");
    assert!(report.tests.iter().all(|test| test.passed()), "{report:?}");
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
async fn an_agent_through_a_whole_module_is_refused_with_what_a_mock_can_replace() {
    let report = run("import \"./ai\" as ai\n\nmock ai.describe(id: String) -> String:\n    return \"x\"\n\ntest t:\n    assert ai.describe(\"7\") == \"x\"\n").await;
    let shown = shown(&report);
    assert_eq!(shown.len(), 1, "{shown:#?}");
    assert!(
        shown[0].starts_with("E0916 a mock cannot replace `ai.describe`: it is an agent of the module imported as `ai`, not a tool or a prompt; a test runs an agent as written"),
        "{shown:#?}"
    );
}

/// `mock ai.lookup(...)` runs: it answers the call made inside the module
/// with no change to the import line. It was refused with E0062 until it
/// was built.
#[tokio::test]
async fn a_mock_through_a_whole_module_runs() {
    let report = run("import \"./ai\" as ai\n\nmock ai.lookup(id: String) -> String:\n    return \"doc \" + id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n").await;
    all_passed(&report, 1);
}

/// The `use` way still runs.
#[tokio::test]
async fn the_use_way_still_runs() {
    let report = run("import \"./ai\" as ai use lookup\n\nmock lookup(id: String) -> String:\n    return \"doc \" + id\n\ntest t:\n    assert ai.describe(\"7\") == \"doc 7\"\n").await;
    all_passed(&report, 1);
}

/// Two modules each with a `lookup`, mocked side by side with no renaming.
/// Each mock answers the call from the test and the call made inside its
/// own module, and a prompt through a module is mocked the same way.
const SIDE_BY_SIDE: &str = "import \"./ai\" as ai
import \"./search\" as search

agent answer(id: String) -> String:
    return ai.summarize(search.lookup(id) + ai.lookup(id))

mock ai.lookup(id: String) -> String:
    return \"doc \" + id

mock search.lookup(id: String) -> String:
    return \"hit \" + id

mock ai.summarize(text: String) -> String:
    return \"short: \" + text

test from_the_test:
    assert ai.lookup(\"1\") == \"doc 1\"
    assert search.lookup(\"1\") == \"hit 1\"

test from_inside_each_module:
    assert ai.describe(\"2\") == \"doc 2\"
    assert search.find(\"2\") == \"hit 2\"

test an_answer_reads_both_sources:
    assert answer(\"7\") == \"short: hit 7doc 7\"
";

/// The same program, written with `use` and renames, as it had to be
/// before a mock could name a member of a module imported whole.
const SIDE_BY_SIDE_WITH_USE: &str = "import \"./ai\" as ai use lookup as ai_lookup, summarize
import \"./search\" as search use lookup as search_lookup

agent answer(id: String) -> String:
    return ai.summarize(search.lookup(id) + ai.lookup(id))

mock ai_lookup(id: String) -> String:
    return \"doc \" + id

mock search_lookup(id: String) -> String:
    return \"hit \" + id

mock summarize(text: String) -> String:
    return \"short: \" + text

test from_the_test:
    assert ai.lookup(\"1\") == \"doc 1\"
    assert search.lookup(\"1\") == \"hit 1\"

test from_inside_each_module:
    assert ai.describe(\"2\") == \"doc 2\"
    assert search.find(\"2\") == \"hit 2\"

test an_answer_reads_both_sources:
    assert answer(\"7\") == \"short: hit 7doc 7\"
";

#[tokio::test]
async fn two_modules_mocked_side_by_side_answer_every_call() {
    all_passed(&run(SIDE_BY_SIDE).await, 3);
}

/// Both spellings give the same result, test by test.
#[tokio::test]
async fn the_two_spellings_give_the_same_result() {
    let qualified = run(SIDE_BY_SIDE).await;
    let with_use = run(SIDE_BY_SIDE_WITH_USE).await;
    all_passed(&with_use, 3);
    let outcome = |report: &CorvidTestReport| report.tests.iter().map(|test| (test.name.clone(), test.passed())).collect::<Vec<_>>();
    assert_eq!(outcome(&qualified), outcome(&with_use));
}

/// A connector's operation is mocked as a tool is. The compiler crashed on
/// such a mock. Nothing is sent: no server is at the address, and the mode
/// the operation would need is not chosen.
#[tokio::test]
async fn a_connectors_operation_is_mocked() {
    let report = run("connector bank:
    base_url: \"http://127.0.0.1:9\"
    timeout: 1s
    redirects: never
    modes: [real]
    published: no
    operation balance(account: Int) -> String:
        GET \"/balance/{account}\"

mock balance(account: Int) -> String:
    return \"mocked \" + account.to_string()

agent told() -> String:
    return balance(7)

test t:
    said = told()
    assert said == \"mocked 7\"
").await;
    all_passed(&report, 1);
}
