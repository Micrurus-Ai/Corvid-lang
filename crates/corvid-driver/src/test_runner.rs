use crate::{
    compile_to_ir_with_config_at_path, load_corvid_config_for, render_all_pretty, Diagnostic,
};
use corvid_runtime::Runtime;
use corvid_vm::{
    run_all_tests_with_options, SnapshotOptions, TestAssertionStatus, TestExecution, TestRunOptions,
    TraceFixtureOptions,
};
use crate::eval_baseline::{eval_baseline_path, EvalBaseline, EvalBaselineRegression, EvalRegressionKind};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum TestRunnerError {
    Io { path: PathBuf, error: std::io::Error },
}

impl fmt::Display for TestRunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, error } => {
                write!(f, "failed to read `{}`: {error}", path.display())
            }
        }
    }
}

impl std::error::Error for TestRunnerError {}

#[derive(Debug, Clone)]
pub struct CorvidTestReport {
    pub source_path: PathBuf,
    pub compile_diagnostics: Vec<Diagnostic>,
    pub tests: Vec<TestExecution>,
    /// The file's `eval` declarations, run after its tests (B49).
    pub evals: Vec<TestExecution>,
    /// How the evals stand against the committed baseline.
    pub baseline: BaselineOutcome,
    /// Set when the run was narrowed to some tests by name.
    pub only: Option<OnlyRun>,
}

/// A run narrowed with `corvid test --only <text>` to the tests whose
/// names contain `text`. The file's evals are left out of such a run, and
/// so is the comparison with their baseline: a baseline is a statement
/// about all of a file's evals.
#[derive(Debug, Clone, PartialEq)]
pub struct OnlyRun {
    pub text: String,
    /// Every test the file declares, in order, run or not.
    pub declared: Vec<String>,
    /// Every eval the file declares, in order, run or not.
    pub declared_evals: Vec<String>,
}

/// How a run's evals stand against `.corvid-evals/<file>.json`.
#[derive(Debug, Clone, PartialEq)]
pub enum BaselineOutcome {
    /// The file has no evals.
    NoEvals,
    /// There is no baseline yet, so the evals are reported, not compared.
    NoBaseline { path: PathBuf },
    /// Compared: the evals that regressed, if any.
    Compared { path: PathBuf, regressions: Vec<EvalBaselineRegression> },
    /// `--update-baseline` wrote the run's scores.
    Updated { path: PathBuf },
    /// The baseline could not be read or written; the run fails rather
    /// than pass without its gate.
    Unusable { message: String },
}

impl CorvidTestReport {
    pub fn passed(&self) -> bool {
        self.compile_diagnostics.is_empty()
            && !(self.tests.is_empty() && self.evals.is_empty())
            && self.tests.iter().all(TestExecution::passed)
            && match &self.baseline {
                BaselineOutcome::Compared { regressions, .. } => regressions.is_empty(),
                BaselineOutcome::Unusable { .. } => false,
                BaselineOutcome::NoEvals | BaselineOutcome::NoBaseline { .. } | BaselineOutcome::Updated { .. } => true,
            }
    }

    pub fn exit_code(&self) -> u8 {
        if self.passed() {
            0
        } else {
            1
        }
    }
}

pub async fn run_tests_at_path(
    path: &Path,
    runtime: &Runtime,
) -> Result<CorvidTestReport, TestRunnerError> {
    run_tests_at_path_with_options(path, runtime, default_test_options(path)).await
}

pub async fn run_tests_at_path_with_options(
    path: &Path,
    runtime: &Runtime,
    options: TestRunOptions,
) -> Result<CorvidTestReport, TestRunnerError> {
    run_checks_at_path(path, runtime, options, false).await
}

/// Run a file's tests, then its evals, and compare the evals with the
/// committed baseline, or write it when `update_baseline` (B49).
pub async fn run_checks_at_path(
    path: &Path,
    runtime: &Runtime,
    options: TestRunOptions,
    update_baseline: bool,
) -> Result<CorvidTestReport, TestRunnerError> {
    run_checks_at_path_only(path, runtime, options, update_baseline, None).await
}

/// [`run_checks_at_path`], narrowed to the tests whose names contain
/// `only` when it is given. A narrowed run leaves the evals out and
/// neither compares nor writes their baseline.
pub async fn run_checks_at_path_only(
    path: &Path,
    runtime: &Runtime,
    options: TestRunOptions,
    update_baseline: bool,
    only: Option<&str>,
) -> Result<CorvidTestReport, TestRunnerError> {
    let source = std::fs::read_to_string(path).map_err(|error| TestRunnerError::Io {
        path: path.to_path_buf(),
        error,
    })?;
    let config = load_corvid_config_for(path);
    let mut ir = match compile_to_ir_with_config_at_path(&source, path, config.as_ref()) {
        Ok(ir) => ir,
        Err(diagnostics) => {
            return Ok(CorvidTestReport {
                source_path: path.to_path_buf(),
                compile_diagnostics: diagnostics,
                tests: Vec::new(),
                evals: Vec::new(),
                baseline: BaselineOutcome::NoEvals,
                only: None,
            });
        }
    };
    keep_from_the_applications_database(&source, path, runtime);
    let only = only.map(|text| {
        let run = OnlyRun {
            text: text.to_string(),
            declared: ir.tests.iter().map(|test| test.name.clone()).collect(),
            declared_evals: ir.evals.iter().map(|eval| eval.name.clone()).collect(),
        };
        ir.tests.retain(|test| test.name.contains(text));
        // Evals are chosen by name as tests are (readiness 194); their
        // baseline is compared for those alone, below.
        ir.evals.retain(|eval| eval.name.contains(text));
        run
    });
    let mut tests = run_all_tests_with_options(&ir, runtime, options.clone()).await;
    let mut evals = if ir.evals.is_empty() {
        Vec::new()
    } else {
        run_all_tests_with_options(&crate::eval_runner::evals_as_tests(&ir), runtime, options).await
    };
    let test_assertions: Vec<(&str, &[corvid_ir::IrEvalAssert])> =
        ir.tests.iter().map(|t| (t.name.as_str(), t.assertions.as_slice())).collect();
    let eval_assertions: Vec<(&str, &[corvid_ir::IrEvalAssert])> =
        ir.evals.iter().map(|e| (e.name.as_str(), e.assertions.as_slice())).collect();
    label_from_source(&mut tests, &test_assertions, &source);
    label_from_source(&mut evals, &eval_assertions, &source);
    // A narrowed run compares the baseline for the evals it chose, and
    // never writes it: a baseline written from some evals would drop the
    // others' scores.
    let baseline = match &only {
        None => baseline_outcome(path, &evals, update_baseline),
        Some(_) if update_baseline => BaselineOutcome::Unusable {
            message: "`--update-baseline` writes every eval's score, and `--only` runs some of them: run `corvid test --update-baseline` without `--only`".to_string(),
        },
        Some(run) => chosen_baseline_outcome(path, &evals, &run.text),
    };
    Ok(CorvidTestReport { source_path: path.to_path_buf(), compile_diagnostics: Vec::new(), tests, evals, baseline, only })
}

/// A test or an eval never opens the application's database: every table
/// operation of the run goes to a database made for the one that is running,
/// from the declarations of `source`, which has compiled. `corvid test` and
/// `corvid eval` both call this, so an eval finds the same tables under each.
pub(crate) fn keep_from_the_applications_database(source: &str, path: &Path, runtime: &Runtime) {
    if let Ok(schemas) = crate::table_schema::table_schemas(source, path) {
        runtime.give_tests_their_own_databases(schemas);
    }
}

/// Name each assertion by what is written in the source, such as
/// `assert summary.urgent`, so a report and the baseline say which
/// assertion they mean. The runner's own labels name only the kind.
fn label_from_source(runs: &mut [TestExecution], declared: &[(&str, &[corvid_ir::IrEvalAssert])], source: &str) {
    for run in runs {
        let Some((_, assertions)) = declared.iter().find(|(name, _)| *name == run.name) else { continue };
        for (execution, assertion) in run.assertions.iter_mut().zip(assertions.iter()) {
            let span = assertion.span();
            let Some(text) = source.get(span.start..span.end.min(source.len())) else { continue };
            let first_line = text.lines().next().unwrap_or("").trim();
            if !first_line.is_empty() {
                execution.label = first_line.to_string();
            }
        }
    }
}

/// [`baseline_outcome`] for a run of the evals whose name holds `text`:
/// compared for those alone. An eval the baseline names that was not
/// chosen is not counted as removed; a chosen one that is gone still is.
fn chosen_baseline_outcome(path: &Path, evals: &[TestExecution], text: &str) -> BaselineOutcome {
    match baseline_outcome(path, evals, false) {
        BaselineOutcome::Compared { mut regressions, path } => {
            regressions.retain(|regression| {
                !matches!(regression.kind, crate::eval_baseline::EvalRegressionKind::Removed) || regression.eval.contains(text)
            });
            BaselineOutcome::Compared { regressions, path }
        }
        // A file whose chosen evals have no baseline yet: nothing to compare.
        BaselineOutcome::NoBaseline { .. } if evals.is_empty() => BaselineOutcome::NoEvals,
        other => other,
    }
}

fn baseline_outcome(path: &Path, evals: &[TestExecution], update: bool) -> BaselineOutcome {
    let baseline_path = eval_baseline_path(path);
    if update {
        return match EvalBaseline::of(evals).write(&baseline_path) {
            Ok(()) => BaselineOutcome::Updated { path: baseline_path },
            Err(error) => BaselineOutcome::Unusable {
                message: format!("cannot write the eval baseline `{}`: {error}", baseline_path.display()),
            },
        };
    }
    match EvalBaseline::read(&baseline_path) {
        Err(message) => BaselineOutcome::Unusable { message },
        // A baseline whose evals were all removed still fails the run.
        Ok(Some(baseline)) => BaselineOutcome::Compared { regressions: baseline.regressions(evals), path: baseline_path },
        Ok(None) if evals.is_empty() => BaselineOutcome::NoEvals,
        Ok(None) => BaselineOutcome::NoBaseline { path: baseline_path },
    }
}

pub fn default_test_options(path: &Path) -> TestRunOptions {
    let update = std::env::var("CORVID_UPDATE_SNAPSHOTS")
        .map(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
        .unwrap_or(false);
    test_options(path, update)
}

pub fn test_options(path: &Path, update_snapshots: bool) -> TestRunOptions {
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("suite");
    TestRunOptions {
        snapshots: Some(SnapshotOptions {
            root: base.join(".corvid-snapshots").join(sanitize_path_segment(stem)),
            update: update_snapshots,
        }),
        trace_fixtures: Some(TraceFixtureOptions {
            root: base.to_path_buf(),
        }),
    }
}

pub fn render_test_report(report: &CorvidTestReport, source: Option<&str>) -> String {
    let mut out = String::new();
    if !report.compile_diagnostics.is_empty() {
        if let Some(source) = source {
            out.push_str(&render_all_pretty(
                &report.compile_diagnostics,
                &report.source_path,
                source,
            ));
        } else {
            for diagnostic in &report.compile_diagnostics {
                out.push_str(&diagnostic.render(&report.source_path, ""));
                out.push('\n');
            }
        }
        return out;
    }

    out.push_str(&format!("corvid test {}\n", report.source_path.display()));
    if let Some(only) = report.only.as_ref().filter(|_| report.tests.is_empty() && report.evals.is_empty()) {
        // Nothing matched: say what the file has, so the next try does.
        out.push_str(&format!("  no test's or eval's name contains `{}`\n", only.text));
        if only.declared.is_empty() {
            out.push_str("  this file declares no tests\n");
        } else {
            out.push_str(&format!("  this file's tests: {}\n", only.declared.join(", ")));
        }
        if !only.declared_evals.is_empty() {
            out.push_str(&format!("  this file's evals: {}\n", only.declared_evals.join(", ")));
        }
        out.push_str("\n0 passed, 0 failed\n");
        return out;
    }
    if report.tests.is_empty() && report.evals.is_empty() {
        out.push_str("  no test declarations found\n");
        out.push_str("\n0 passed, 0 failed\n");
        return out;
    }

    let mut passed = 0_usize;
    let mut failed = 0_usize;
    for test in &report.tests {
        if test.passed() {
            passed += 1;
            let updated = test.updated_snapshot_count();
            if updated == 0 {
                out.push_str(&format!("  PASS {}\n", test.name));
            } else {
                out.push_str(&format!(
                    "  PASS {} ({} snapshot{})\n",
                    test.name,
                    updated,
                    if updated == 1 { " updated" } else { "s updated" }
                ));
            }
        } else {
            failed += 1;
            out.push_str(&format!("  FAIL {}\n", test.name));
            if let Some(error) = &test.setup_error {
                out.push_str(&format!("    setup error: {error}\n"));
            }
            for assertion in &test.assertions {
                if assertion.status == TestAssertionStatus::Passed {
                    continue;
                }
                out.push_str(&format!(
                    "    {:?}: {}",
                    assertion.status, assertion.label
                ));
                if let Some(message) = &assertion.message {
                    out.push_str(&format!(" - {message}"));
                }
                out.push('\n');
            }
        }
    }
    // A file of evals alone has no test line to report.
    if !report.tests.is_empty() {
        out.push_str(&format!("\n{passed} passed, {failed} failed\n"));
    }
    if let Some(only) = &report.only {
        out.push_str(&format!(
            "ran {} of {} tests: those with `{}` in their name\n",
            report.tests.len(),
            only.declared.len(),
            only.text
        ));
        if !only.declared_evals.is_empty() {
            out.push_str(&format!(
                "ran {} of {} evals: those with `{}` in their name, against the baseline for those alone\n",
                report.evals.len(),
                only.declared_evals.len(),
                only.text
            ));
        }
    }
    render_evals(report, &mut out);
    out
}

/// Each eval's score, against its baseline when there is one, and what
/// the run concludes from them.
fn render_evals(report: &CorvidTestReport, out: &mut String) {
    if report.evals.is_empty() && !matches!(report.baseline, BaselineOutcome::Compared { .. } | BaselineOutcome::Unusable { .. }) {
        return;
    }
    let (baseline, regressions) = match &report.baseline {
        BaselineOutcome::Compared { path, regressions } => (EvalBaseline::read(path).ok().flatten(), regressions.as_slice()),
        _ => (None, &[][..]),
    };
    out.push_str("\nevals:\n");
    let width = report.evals.iter().map(|eval| eval.name.len()).max().unwrap_or(0);
    for eval in &report.evals {
        let base = baseline.as_ref().and_then(|b| b.evals.iter().find(|e| e.name == eval.name));
        let regression = regressions.iter().find(|r| r.eval == eval.name);
        let compared = match base {
            Some(base) => format!("  (baseline {:.2})", base.score),
            None if baseline.is_some() => "  (new)".to_string(),
            None => String::new(),
        };
        let flag = if regression.is_some() { "  REGRESSED" } else { "" };
        out.push_str(&format!("  {:<width$}  {:.2}{compared}{flag}\n", eval.name, eval.score()));
        if let Some(error) = &eval.setup_error {
            out.push_str(&format!("    setup error: {error}\n"));
        }
        match regression.map(|r| &r.kind) {
            Some(EvalRegressionKind::Lower { assertions, .. }) => {
                for (label, score, baseline) in assertions {
                    out.push_str(&format!("    {label}: {score:.2} (baseline {baseline:.2})\n"));
                }
            }
            _ => {
                for assertion in eval.assertions.iter().filter(|a| a.status != TestAssertionStatus::Passed) {
                    out.push_str(&format!("    {:?}: {}", assertion.status, assertion.label));
                    if let Some(message) = &assertion.message {
                        out.push_str(&format!(" - {message}"));
                    }
                    out.push('\n');
                }
            }
        }
    }
    for regression in regressions {
        if regression.kind == EvalRegressionKind::Removed {
            out.push_str(&format!("  {}  removed, but in the baseline  REGRESSED\n", regression.eval));
        }
    }
    match &report.baseline {
        BaselineOutcome::NoBaseline { path } => out.push_str(&format!(
            "\nNo eval baseline yet, so the evals are reported, not compared. Record one with `corvid test --update-baseline` and commit `{}`.\n",
            path.display()
        )),
        BaselineOutcome::Updated { path } => {
            out.push_str(&format!("\nRecorded the eval baseline in `{}`.\n", path.display()))
        }
        BaselineOutcome::Compared { regressions, .. } if !regressions.is_empty() => out.push_str(&format!(
            "\nFAILED: {} eval{} regressed against the baseline. If the change is intended, record it with `corvid test --update-baseline`.\n",
            regressions.len(),
            if regressions.len() == 1 { "" } else { "s" }
        )),
        BaselineOutcome::Compared { .. } => out.push_str("\nNo eval regressed against the baseline.\n"),
        BaselineOutcome::Unusable { message } => out.push_str(&format!("\nFAILED: {message}\n")),
        BaselineOutcome::NoEvals => {}
    }
}

fn sanitize_path_segment(raw: &str) -> String {
    let sanitized: String = raw
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' { ch } else { '_' })
        .collect();
    if sanitized.is_empty() {
        "suite".into()
    } else {
        sanitized
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_trace_schema::{
        write_events_to_path, TraceEvent, SCHEMA_VERSION, WRITER_INTERPRETER,
    };
    use corvid_runtime::{ProgrammaticApprover, Runtime};
    use std::sync::Arc;

    fn runtime() -> Runtime {
        Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .build()
    }

    #[tokio::test]
    async fn run_tests_at_path_reports_pass_and_fail() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("suite.cor");
        std::fs::write(
            &path,
            r#"
test math_pass:
    x = 20 + 22
    assert x == 42

test math_fail:
    x = 1
    assert x == 2
"#,
        )
        .expect("write");

        let report = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert_eq!(report.tests.len(), 2);
        assert!(report.tests[0].passed());
        assert!(!report.tests[1].passed());
        assert_eq!(report.exit_code(), 1);
    }

    #[tokio::test]
    async fn run_tests_at_path_fails_when_no_tests_exist() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("empty.cor");
        std::fs::write(
            &path,
            r#"
agent answer() -> Int:
    return 42
"#,
        )
        .expect("write");

        let report = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert!(report.tests.is_empty());
        assert_eq!(report.exit_code(), 1);
    }

    #[tokio::test]
    async fn run_tests_at_path_uses_fixture_and_mock_declarations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("mocked.cor");
        std::fs::write(
            &path,
            r#"
tool lookup_score(id: String) -> Int

fixture order_id() -> String:
    return "ord_42"

mock lookup_score(id: String) -> Int:
    if id == "ord_42":
        return 42
    return 0

test mocked_tool_contract:
    score = lookup_score(order_id())
    assert score == 42
"#,
        )
        .expect("write");

        let report = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert_eq!(report.tests.len(), 1);
        assert!(report.tests[0].passed(), "report: {report:?}");
        assert_eq!(report.exit_code(), 0);
    }

    #[tokio::test]
    async fn a_mock_for_a_streaming_prompt_yields_its_items_to_the_reader() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("streamed.cor");
        std::fs::write(
            &path,
            r#"
type Finding:
    line: Int
    message: String

prompt review(code: String) -> Stream<Finding>:
    "List the problems in {code}"

mock review(code: String) -> Stream<Finding>:
    yield Finding(3, "unused " + code)
    yield Finding(7, "shadowed")
    yield Finding(9, "never read")

agent first_two(code: String) -> String:
    seen = ""
    count = 0
    for finding in review(code):
        seen = seen + finding.line.to_string() + ":" + finding.message + ";"
        count = count + 1
        if count == 2:
            break
    return seen

test a_streamed_review_is_read_item_by_item:
    seen = ""
    for finding in review("x"):
        seen = seen + finding.line.to_string() + ";"
    assert seen == "3;7;9;"

test a_reader_can_stop_early:
    assert first_two("x") == "3:unused x;7:shadowed;"
"#,
        )
        .expect("write");

        let report = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert_eq!(report.tests.len(), 2);
        assert!(report.passed(), "report: {report:?}");
    }

    #[tokio::test]
    async fn run_tests_at_path_creates_snapshot_then_detects_diff_and_updates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("snap.cor");
        std::fs::write(
            &path,
            r#"
test snapshot_contract:
    value = "v1"
    assert_snapshot value
"#,
        )
        .expect("write");

        let first = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert!(first.passed(), "report: {first:?}");
        assert_eq!(first.tests[0].assertions[0].status, TestAssertionStatus::Updated);

        std::fs::write(
            &path,
            r#"
test snapshot_contract:
    value = "v2"
    assert_snapshot value
"#,
        )
        .expect("rewrite");
        let diff = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert!(!diff.passed(), "report: {diff:?}");
        assert_eq!(diff.tests[0].assertions[0].status, TestAssertionStatus::Failed);
        assert!(diff.tests[0].assertions[0]
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("--- expected"));

        let updated = run_tests_at_path_with_options(&path, &runtime(), test_options(&path, true))
            .await
            .expect("run update");
        assert!(updated.passed(), "report: {updated:?}");
        assert_eq!(
            updated.tests[0].assertions[0].status,
            TestAssertionStatus::Updated
        );
    }

    #[tokio::test]
    async fn run_tests_at_path_resolves_trace_fixtures_relative_to_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let trace_path = dir.path().join("refund.jsonl");
        write_events_to_path(
            &trace_path,
            &[
                TraceEvent::SchemaHeader {
                    version: SCHEMA_VERSION,
                    writer: WRITER_INTERPRETER.into(),
                    commit_sha: None,
                    source_path: Some("refund.cor".into()),
                    tzdb_version: None,
                    ts_ms: 0,
                    run_id: "run-1".into(),
                },
                TraceEvent::RunStarted {
                    ts_ms: 1,
                    run_id: "run-1".into(),
                    agent: "refund_bot".into(),
                    args: vec![],
                },
                TraceEvent::ToolCall {
                    ts_ms: 2,
                    run_id: "run-1".into(),
                    tool: "get_order".into(),
                    args: vec![serde_json::json!("ord_42")],
                },
                TraceEvent::ToolCall {
                    ts_ms: 3,
                    run_id: "run-1".into(),
                    tool: "issue_refund".into(),
                    args: vec![serde_json::json!("ord_42")],
                },
                TraceEvent::RunCompleted {
                    ts_ms: 4,
                    run_id: "run-1".into(),
                    ok: true,
                    result: Some(serde_json::json!(true)),
                    error: None,
                },
            ],
        )
        .expect("write trace");
        let path = dir.path().join("suite.cor");
        std::fs::write(
            &path,
            r#"
tool get_order(id: String) -> String
tool issue_refund(id: String) -> String

test trace_contract from_trace "refund.jsonl":
    assert called get_order before issue_refund
"#,
        )
        .expect("write source");

        let report = run_tests_at_path(&path, &runtime()).await.expect("run");
        assert!(report.passed(), "report: {report:?}");
    }
}
