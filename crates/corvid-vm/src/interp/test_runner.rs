use super::{Flow, Interpreter};
use super::test_trace::{evaluate_trace_assertion, load_trace_fixture, TraceFixture};
use crate::conv::value_to_json;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::Span;
use corvid_ir::{IrEvalAssert, IrExpr, IrFile, IrTest};
use corvid_runtime::Runtime;
use std::path::{Path, PathBuf};

/// Execute one lowered `test` declaration and evaluate its assertions.
///
/// This intentionally lives beside the interpreter rather than in the driver:
/// setup bodies and assertion expressions must use the same evaluator as
/// agents, including tool/prompt dispatch and runtime errors.
pub async fn run_test(
    ir: &IrFile,
    test_name: &str,
    runtime: &Runtime,
) -> Result<TestExecution, InterpError> {
    let test = ir
        .tests
        .iter()
        .find(|test| test.name == test_name)
        .ok_or_else(|| {
            InterpError::new(
                InterpErrorKind::DispatchFailed(format!("no test named `{test_name}`")),
                Span::new(0, 0),
            )
        })?;
    run_test_decl(ir, test, runtime, &TestRunOptions::default()).await
}

pub async fn run_all_tests(ir: &IrFile, runtime: &Runtime) -> Vec<TestExecution> {
    run_all_tests_with_options(ir, runtime, TestRunOptions::default()).await
}

pub async fn run_all_tests_with_options(
    ir: &IrFile,
    runtime: &Runtime,
    options: TestRunOptions,
) -> Vec<TestExecution> {
    let mut results = Vec::with_capacity(ir.tests.len());
    for test in &ir.tests {
        match run_test_decl(ir, test, runtime, &options).await {
            Ok(result) => results.push(result),
            Err(error) => results.push(TestExecution {
                name: test.name.clone(),
                assertions: Vec::new(),
                setup_error: Some(in_a_report(&error)),
            }),
        }
    }
    results
}

async fn run_test_decl(
    ir: &IrFile,
    test: &IrTest,
    runtime: &Runtime,
    options: &TestRunOptions,
) -> Result<TestExecution, InterpError> {
    let fixture = load_test_trace_fixture(test, options).transpose().map_err(|message|
        InterpError::new(InterpErrorKind::Other(message), test.span))?;
    let fixture = fixture.as_ref();
    // Metadata-only assertions also work with older, inspection-only traces.
    let executes_code = !test.body.stmts.is_empty() || test.assertions.iter().any(|assertion|
        matches!(assertion, IrEvalAssert::Value { .. } | IrEvalAssert::Snapshot { .. } | IrEvalAssert::StopsAt { .. } | IrEvalAssert::Refused { .. }
            | IrEvalAssert::Similar { .. } | IrEvalAssert::Judged { .. }));
    let replay = fixture.filter(|_| executes_code).map(fixture_runtime).transpose()
        .map_err(|message| InterpError::new(InterpErrorKind::Other(message), test.span))?;
    let runtime = replay.as_ref().unwrap_or(runtime);
    // `approvals: approve all | deny all` decides every `approve` the
    // body reaches. With no line the runtime's own approver stands, which
    // under `corvid test` refuses and says to write one.
    let decided = test.approvals.map(|approvals| {
        runtime.with_approver(std::sync::Arc::new(match approvals {
            corvid_ast::CheckApprovals::ApproveAll => corvid_runtime::ProgrammaticApprover::always_yes(),
            corvid_ast::CheckApprovals::DenyAll => corvid_runtime::ProgrammaticApprover::always_no(),
        }))
    });
    let runtime = decided.as_ref().unwrap_or(runtime);
    // Each test finds its tables with no rows, in a database of its own;
    // under `corvid test` the application's is never opened.
    runtime.start_a_test_with_empty_databases();
    let mut interp = Interpreter::new(ir, runtime).with_mocks();
    // The test's own calls to actions are made as its `caller:` line says.
    interp.test_caller = test.caller.as_ref();
    run_test_setup(&mut interp, test).await?;

    let mut assertions = Vec::with_capacity(test.assertions.len());
    for (index, assertion) in test.assertions.iter().enumerate() {
        assertions.push(
            eval_test_assertion(
                ir,
                test,
                runtime,
                &mut interp,
                assertion,
                index,
                options,
                fixture,
            )
            .await,
        );
    }
    Ok(TestExecution {
        name: test.name.clone(),
        assertions,
        setup_error: None,
    })
}

async fn run_test_setup<'ir>(
    interp: &mut Interpreter<'ir>,
    test: &'ir IrTest,
) -> Result<(), InterpError> {
    // Evals also use this runner, but a missing answer there still
    // matters to the score. Only tests can settle the notice; an eval is
    // told as the fallback answers.
    if interp.runtime.fallback_notices_held_for_tests() && !interp.ir.evals.iter().any(|eval| eval.id == test.id) {
        interp.test_fallbacks = Some(Box::default());
    }
    match interp.eval_block(&test.body).await? {
        Flow::Normal => Ok(()),
        Flow::Return(_) => Err(InterpError::new(
            InterpErrorKind::Other("test setup returned before assertions".into()),
            test.span,
        )),
        Flow::Break | Flow::Continue => Err(InterpError::new(
            InterpErrorKind::Other("loop control flow escaped test setup".into()),
            test.span,
        )),
    }
}

async fn eval_test_assertion<'ir>(
    ir: &'ir IrFile,
    test: &'ir IrTest,
    runtime: &'ir Runtime,
    interp: &mut Interpreter<'ir>,
    assertion: &'ir IrEvalAssert,
    assertion_index: usize,
    options: &TestRunOptions,
    trace_fixture: Option<&TraceFixture>,
) -> TestAssertionExecution {
    match assertion {
        IrEvalAssert::Value {
            expr,
            confidence,
            runs,
            ..
        } => {
            if confidence.is_some() || runs.is_some() {
                eval_statistical_value_assertion(ir, test, runtime, assertion, trace_fixture).await
            } else {
                eval_value_assertion(interp, expr, assertion_label(assertion)).await
            }
        }
        IrEvalAssert::Snapshot { expr, .. } => {
            eval_snapshot_assertion(interp, expr, assertion_label(assertion), &test.name, assertion_index, options).await
        }
        IrEvalAssert::Similar {
            expr,
            expected,
            min,
            ..
        } => eval_similar_assertion(interp, expr, expected, *min, assertion_label(assertion)).await,
        IrEvalAssert::Judged {
            expr,
            criteria,
            min,
            ..
        } => {
            eval_judged_assertion(interp, runtime, expr, criteria, *min, assertion_label(assertion))
                .await
        }
        IrEvalAssert::StopsAt { call, label, .. } => {
            eval_stops_at_assertion(interp, call, label, assertion_label(assertion)).await
        }
        IrEvalAssert::Refused { call, because, .. } => {
            eval_refused_assertion(interp, call, *because, assertion_label(assertion)).await
        }
        IrEvalAssert::Called { .. }
        | IrEvalAssert::Approved { .. }
        | IrEvalAssert::Cost { .. }
        | IrEvalAssert::Ordering { .. } => eval_trace_assertion(assertion, trace_fixture),
    }
}

/// `assert <call> stops at <Label>`: passes when the call asked for the
/// approval `<Label>`, was told no, and stopped there, which also means
/// nothing after that `approve` line ran. It fails saying which, when the
/// call returned, stopped at another approval, or stopped for another
/// reason (docs/proposals/approvals-a-developer-can-try-and-test.md).
async fn eval_stops_at_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    call: &'ir IrExpr,
    wanted: &str,
    label: String,
) -> TestAssertionExecution {
    let failed = |message: String| (TestAssertionStatus::Failed, Some(message));
    let (status, message) = match interp.eval_expr(call).await {
        Ok(flow) => {
            let value = match flow.into_value() {
                Ok(value) | Err(value) => value,
            };
            failed(format!(
                "the call did not stop at `{wanted}`: it returned {}",
                crate::repl_display::render_value(&value)
            ))
        }
        Err(error) => match denied_at(&error) {
            Some(at) if at == wanted => (TestAssertionStatus::Passed, None),
            Some(at) => failed(format!("the call stopped at the approval `{at}`, not at `{wanted}`")),
            None => failed(format!("the call did not stop at `{wanted}`: {}", in_a_report(&error))),
        },
    };
    TestAssertionExecution { label, status, message, measured: None }
}

/// `assert refused <call> because <reason>`: passes when the test's
/// caller was refused the call for that reason, before the action ran. It
/// fails, saying what happened, when the call was admitted and returned,
/// was refused for the other reason, or stopped for anything else: an
/// approval, an `Err` it returned, a crash. A refusal of another action,
/// called to make this one's argument, says nothing about this one: it
/// fails too, naming the action that was refused.
async fn eval_refused_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    call: &'ir IrExpr,
    wanted: corvid_ast::RefusalReason,
    label: String,
) -> TestAssertionExecution {
    use crate::errors::TestCallerRefusal;
    use corvid_ast::RefusalReason;
    let failed = |message: String| (TestAssertionStatus::Failed, Some(message));
    let wanted_word = wanted.word();
    let (status, message) = match interp.eval_expr(call).await {
        Ok(flow) => match flow.into_value() {
            Ok(value) => failed(format!(
                "the call was not refused ({wanted_word}): it was let through and returned {}",
                crate::repl_display::render_value(&value)
            )),
            Err(value) => failed(format!(
                "the call was not refused ({wanted_word}): it was let through and returned the error {}",
                crate::repl_display::render_value(&value)
            )),
        },
        Err(error) => match (&error.kind, wanted) {
            (InterpErrorKind::RefusedForTestCaller { .. }, _) if error.span != call.span => {
                failed(format!("the call was never made, because an argument's own call was refused first: {}", in_a_report(&error)))
            }
            (InterpErrorKind::RefusedForTestCaller { refusal: TestCallerRefusal::SignedOut, .. }, RefusalReason::SignedOut)
            | (InterpErrorKind::RefusedForTestCaller { refusal: TestCallerRefusal::Lacks { .. }, .. }, RefusalReason::Forbidden) => {
                (TestAssertionStatus::Passed, None)
            }
            (InterpErrorKind::RefusedForTestCaller { .. }, _) => {
                failed(format!("the call was refused, but not because {wanted_word}: {}", in_a_report(&error)))
            }
            _ => failed(format!("the call was not refused ({wanted_word}): {}", in_a_report(&error))),
        },
    };
    TestAssertionExecution { label, status, message, measured: None }
}

/// The approval a call was told no at, when that is why it stopped.
fn denied_at(error: &InterpError) -> Option<&str> {
    match &error.kind {
        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::ApprovalDenied { action }) => Some(action),
        InterpErrorKind::ApprovalDenied(action) => Some(action),
        _ => None,
    }
}

/// Slice 46h: deterministic word-set similarity. Both values render
/// to text; lowercase alphanumeric word sets compare by Jaccard
/// index. No LLM cost — the cheap regression gate.
async fn eval_similar_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    expr: &'ir IrExpr,
    expected: &'ir IrExpr,
    min: f64,
    label: String,
) -> TestAssertionExecution {
    let render = |v: &Value| match v {
        Value::String(s) => s.to_string(),
        other => crate::conv::value_to_json(other).to_string(),
    };
    let actual = match interp.eval_expr(expr).await.map(|f| f.into_value()) {
        Ok(Ok(v)) | Ok(Err(v)) => render(&v),
        Err(e) => {
            return TestAssertionExecution {
                label,
                status: TestAssertionStatus::Error,
                message: Some(in_a_report(&e)),
                measured: None,
            }
        }
    };
    let wanted = match interp.eval_expr(expected).await.map(|f| f.into_value()) {
        Ok(Ok(v)) | Ok(Err(v)) => render(&v),
        Err(e) => {
            return TestAssertionExecution {
                label,
                status: TestAssertionStatus::Error,
                message: Some(in_a_report(&e)),
                measured: None,
            }
        }
    };
    let score = word_jaccard(&actual, &wanted);
    if score >= min {
        TestAssertionExecution {
            label,
            status: TestAssertionStatus::Passed,
            message: None,
            measured: Some(score),
        }
    } else {
        TestAssertionExecution {
            label,
            status: TestAssertionStatus::Failed,
            message: Some(format!(
                "similarity {score:.3} is below min {min} (actual: {actual:?}, expected: {wanted:?})"
            )),
            measured: Some(score),
        }
    }
}

fn word_jaccard(a: &str, b: &str) -> f64 {
    let words = |s: &str| -> std::collections::HashSet<String> {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| w.to_lowercase())
            .collect()
    };
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() && wb.is_empty() {
        return 1.0;
    }
    let intersection = wa.intersection(&wb).count() as f64;
    let union = wa.union(&wb).count() as f64;
    intersection / union
}

/// Slice 46h: LLM-judge assertion. The judge call flows through
/// the NORMAL LLM path — traced, cost-accounted, mockable — so
/// eval `--max-spend` accounting and replay both see it.
async fn eval_judged_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    runtime: &'ir Runtime,
    expr: &'ir IrExpr,
    criteria: &str,
    min: f64,
    label: String,
) -> TestAssertionExecution {
    let value = match interp.eval_expr(expr).await.map(|f| f.into_value()) {
        Ok(Ok(v)) | Ok(Err(v)) => v,
        Err(e) => {
            return TestAssertionExecution {
                label,
                status: TestAssertionStatus::Error,
                message: Some(in_a_report(&e)),
                measured: None,
            }
        }
    };
    let rendered_value = match &value {
        Value::String(s) => s.to_string(),
        other => crate::conv::value_to_json(other).to_string(),
    };
    let score = match crate::interp::prompt::judge_score(runtime, criteria, &rendered_value)
        .await
    {
        Ok(score) => score,
        Err(e) => {
            return TestAssertionExecution {
                label,
                status: TestAssertionStatus::Error,
                message: Some(e),
                measured: None,
            }
        }
    };
    if score >= min {
        TestAssertionExecution {
            label,
            status: TestAssertionStatus::Passed,
            message: None,
            measured: Some(score.clamp(0.0, 1.0)),
        }
    } else {
        TestAssertionExecution {
            label,
            status: TestAssertionStatus::Failed,
            message: Some(format!("judge score {score:.3} is below min {min}")),
            measured: Some(score.clamp(0.0, 1.0)),
        }
    }
}

fn fixture_runtime(fixture: &TraceFixture) -> Result<Runtime, String> {
    let replay = Runtime::builder().replay_from(&fixture.path).build();
    let (agent, args) = fixture.events.iter().find_map(|event| match event {
        corvid_runtime::TraceEvent::RunStarted { agent, args, .. } => Some((agent, args)),
        _ => None,
    }).ok_or("trace fixture is missing its run entry")?;
    replay.prepare_run(agent, args).map_err(|err| err.to_string())?;
    Ok(replay)
}

fn load_test_trace_fixture(
    test: &IrTest,
    options: &TestRunOptions,
) -> Option<Result<TraceFixture, String>> {
    let spec = test.trace_fixture.as_deref()?;
    let root = options
        .trace_fixtures
        .as_ref()
        .map(|options| options.root.as_path())
        .unwrap_or_else(|| Path::new("."));
    Some(load_trace_fixture(spec, root))
}

fn eval_trace_assertion(
    assertion: &IrEvalAssert,
    trace_fixture: Option<&TraceFixture>,
) -> TestAssertionExecution {
    let label = assertion_label(assertion);
    let Some(fixture) = trace_fixture else {
        return TestAssertionExecution {
            label,
            status: TestAssertionStatus::Unsupported,
            message: Some(
                "trace assertions require `test name from_trace \"trace.jsonl\":`".into(),
            ),
            measured: None,
        };
    };
    match evaluate_trace_assertion(assertion, fixture) {
        Ok(message) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Passed,
            message,
            measured: None,
        },
        Err(message) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Failed,
            message: Some(message),
            measured: None,
        },
    }
}

async fn eval_snapshot_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    expr: &'ir IrExpr,
    label: String,
    test_name: &str,
    assertion_index: usize,
    options: &TestRunOptions,
) -> TestAssertionExecution {
    let Some(snapshot_options) = &options.snapshots else {
        return TestAssertionExecution {
            label,
            status: TestAssertionStatus::Unsupported,
            message: Some("snapshot assertions require file-backed test options".into()),
            measured: None,
        };
    };
    let value = match interp.eval_expr(expr).await {
        Ok(flow) => match flow.into_value() {
            Ok(value) | Err(value) => value,
        },
        Err(error) => {
            return TestAssertionExecution {
                label,
                status: TestAssertionStatus::Error,
                message: Some(in_a_report(&error)),
                measured: None,
            };
        }
    };
    let actual = snapshot_text(&value);
    let path = snapshot_path(&snapshot_options.root, test_name, assertion_index);
    if let Err(error) = std::fs::create_dir_all(&snapshot_options.root) {
        return TestAssertionExecution {
            label,
            status: TestAssertionStatus::Error,
            message: Some(format!(
                "failed to create snapshot directory `{}`: {error}",
                snapshot_options.root.display()
            )),
            measured: None,
        };
    }
    match std::fs::read_to_string(&path) {
        Ok(expected) if expected == actual => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Passed,
            message: Some(format!("matched `{}`", path.display())),
            measured: None,
        },
        Ok(_) if snapshot_options.update => match std::fs::write(&path, actual.as_bytes()) {
            Ok(()) => TestAssertionExecution {
                label,
                status: TestAssertionStatus::Updated,
                message: Some(format!("updated `{}`", path.display())),
                measured: None,
            },
            Err(error) => TestAssertionExecution {
                label,
                status: TestAssertionStatus::Error,
                message: Some(format!("failed to update `{}`: {error}", path.display())),
                measured: None,
            },
        },
        Ok(expected) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Failed,
            message: Some(format!(
                "snapshot mismatch at `{}`\n{}",
                path.display(),
                snapshot_diff(&expected, &actual)
            )),
            measured: None,
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::write(&path, actual.as_bytes()) {
                Ok(()) => TestAssertionExecution {
                    label,
                    status: TestAssertionStatus::Updated,
                    message: Some(format!("created `{}`", path.display())),
                    measured: None,
                },
                Err(error) => TestAssertionExecution {
                    label,
                    status: TestAssertionStatus::Error,
                    message: Some(format!("failed to write `{}`: {error}", path.display())),
                    measured: None,
                },
            }
        }
        Err(error) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Error,
            message: Some(format!("failed to read `{}`: {error}", path.display())),
            measured: None,
        },
    }
}

async fn eval_statistical_value_assertion<'ir>(
    ir: &'ir IrFile,
    test: &'ir IrTest,
    runtime: &'ir Runtime,
    assertion: &'ir IrEvalAssert,
    fixture: Option<&TraceFixture>,
) -> TestAssertionExecution {
    let IrEvalAssert::Value {
        expr,
        confidence,
        runs,
        ..
    } = assertion else {
        unreachable!("caller only passes value assertions");
    };
    let runs = runs.unwrap_or(1);
    let confidence = confidence.unwrap_or(1.0);
    let mut passed = 0_u64;
    for _ in 0..runs {
        let replay = match fixture.map(fixture_runtime).transpose() {
            Ok(replay) => replay,
            Err(message) => return TestAssertionExecution {
                label: assertion_label(assertion), status: TestAssertionStatus::Error, message: Some(message),
                measured: None,
            },
        };
        let mut fresh = Interpreter::new(ir, replay.as_ref().unwrap_or(runtime)).with_mocks();
        fresh.test_caller = test.caller.as_ref();
        if let Err(error) = run_test_setup(&mut fresh, test).await {
            return TestAssertionExecution {
                label: assertion_label(assertion),
                status: TestAssertionStatus::Error,
                message: Some(format!("statistical setup failed: {error}")),
                measured: None,
            };
        }
        match eval_bool_assertion(&mut fresh, expr, &mut None).await {
            Ok(true) => passed += 1,
            Ok(false) => {}
            Err(error) => {
                return TestAssertionExecution {
                    label: assertion_label(assertion),
                    status: TestAssertionStatus::Error,
                    message: Some(in_a_report(&error)),
                    measured: None,
                };
            }
        }
    }
    let observed = passed as f64 / runs as f64;
    if observed >= confidence {
        TestAssertionExecution {
            label: assertion_label(assertion),
            status: TestAssertionStatus::Passed,
            message: Some(format!(
                "{passed}/{runs} runs passed; observed confidence {observed:.3} >= required {confidence:.3}"
            )),
            measured: Some(observed),
        }
    } else {
        TestAssertionExecution {
            label: assertion_label(assertion),
            status: TestAssertionStatus::Failed,
            message: Some(format!(
                "{passed}/{runs} runs passed; observed confidence {observed:.3} < required {confidence:.3}"
            )),
            measured: Some(observed),
        }
    }
}

async fn eval_value_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    expr: &'ir IrExpr,
    label: String,
) -> TestAssertionExecution {
    let mut compared = None;
    match eval_bool_assertion(interp, expr, &mut compared).await {
        Ok(true) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Passed,
            message: None,
            measured: None,
        },
        Ok(false) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Failed,
            // A comparison that failed says what it compared: "evaluated
            // to false" alone left the reader to add a print and run again.
            message: Some(match compared {
                Some((left, right)) => {
                    let (left, right) = (crate::repl_display::render_value(&left), crate::repl_display::render_value(&right));
                    match corvid_runtime::shown_text::told_apart(&left, &right) {
                        Some((left, right)) => format!(
                            "assertion evaluated to false\n      left:  {left}\n      right: {right}\n      The two look the same. A character that cannot be seen, or that looks like a space, is written by its number."
                        ),
                        None => format!("assertion evaluated to false\n      left:  {left}\n      right: {right}"),
                    }
                }
                None => "assertion evaluated to false".into(),
            }),
            measured: None,
        },
        Err(error) => TestAssertionExecution {
            label,
            status: TestAssertionStatus::Error,
            message: Some(in_a_report(&error)),
            measured: None,
        },
    }
}

/// Evaluate an assertion to its `Bool`. When the assertion is a
/// comparison (`a == b`, `a < b`, ...), its two sides are evaluated once
/// each, compared by the operator's own rule, and left in `compared` for
/// the failure message.
async fn eval_bool_assertion<'ir>(
    interp: &mut Interpreter<'ir>,
    expr: &'ir IrExpr,
    compared: &mut Option<(Value, Value)>,
) -> Result<bool, InterpError> {
    use corvid_ast::BinaryOp::{Eq, Gt, GtEq, Lt, LtEq, NotEq};
    let value = match &expr.kind {
        corvid_ir::IrExprKind::BinOp { op, left, right } if matches!(op, Eq | NotEq | Lt | LtEq | Gt | GtEq) => {
            let lhs = match interp.eval_expr(left).await?.into_value() {
                Ok(value) | Err(value) => value,
            };
            let notice = interp.test_fallbacks.as_ref().and_then(|check| check.answer(left));
            let rhs = match interp.eval_expr(right).await?.into_value() {
                Ok(value) | Err(value) => value,
            };
            let outcome = super::eval_binop(*op, lhs.clone(), rhs.clone(), expr.span, false)?;
            *compared = Some((lhs, rhs));
            if *op == Eq && matches!(outcome, Value::Bool(true)) {
                super::test_fallbacks::checked_equal(notice, interp.test_fallbacks.as_ref().and_then(|check| check.answer(right)));
            }
            // A comparison with a grounded side is a grounded `Bool`.
            match outcome {
                Value::Grounded(grounded) => grounded.inner.get().clone(),
                other => other,
            }
        }
        _ => match interp.eval_expr(expr).await?.into_value() {
            Ok(value) | Err(value) => value,
        },
    };
    match value {
        Value::Bool(value) => Ok(value),
        other => Err(InterpError::new(
            InterpErrorKind::TypeMismatch {
                expected: "Bool".into(),
                got: other.type_name(),
            },
            expr.span,
        )),
    }
}

fn assertion_label(assertion: &IrEvalAssert) -> String {
    match assertion {
        IrEvalAssert::Value { .. } => "assert <expr>".into(),
        IrEvalAssert::Similar { min, .. } => format!("assert similar ... min {min}"),
        IrEvalAssert::Judged { criteria, min, .. } => {
            format!("assert judged {criteria:?} min {min}")
        }
        IrEvalAssert::Snapshot { .. } => "assert_snapshot <expr>".into(),
        IrEvalAssert::Called { name, .. } => format!("assert called {name}"),
        IrEvalAssert::Approved { label, .. } => format!("assert approved {label}"),
        IrEvalAssert::StopsAt { label, .. } => format!("assert <call> stops at {label}"),
        IrEvalAssert::Refused { because, .. } => format!("assert refused <call> because {}", because.word()),
        IrEvalAssert::Cost { bound, .. } => format!("assert cost < {bound}"),
        IrEvalAssert::Ordering {
            before_name,
            after_name,
            ..
        } => format!("assert called {before_name} before {after_name}"),
    }
}

fn snapshot_text(value: &Value) -> String {
    let json = value_to_json(value);
    let mut text = serde_json::to_string_pretty(&json).unwrap_or_else(|_| "null".into());
    text.push('\n');
    text
}

fn snapshot_path(root: &Path, test_name: &str, assertion_index: usize) -> PathBuf {
    root.join(format!(
        "{}__{:03}.snap",
        sanitize_snapshot_segment(test_name),
        assertion_index + 1
    ))
}

fn sanitize_snapshot_segment(raw: &str) -> String {
    let sanitized: String = raw
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' { ch } else { '_' })
        .collect();
    if sanitized.is_empty() {
        "snapshot".into()
    } else {
        sanitized
    }
}

fn snapshot_diff(expected: &str, actual: &str) -> String {
    let expected_lines: Vec<&str> = expected.lines().collect();
    let actual_lines: Vec<&str> = actual.lines().collect();
    let max = expected_lines.len().max(actual_lines.len());
    let mut out = String::from("--- expected\n+++ actual\n");
    for index in 0..max {
        match (expected_lines.get(index), actual_lines.get(index)) {
            (Some(left), Some(right)) if left == right => {}
            (Some(left), Some(right)) => {
                out.push_str(&format!("- {left}\n+ {right}\n"));
            }
            (Some(left), None) => out.push_str(&format!("- {left}\n")),
            (None, Some(right)) => out.push_str(&format!("+ {right}\n")),
            (None, None) => {}
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct TestRunOptions {
    pub snapshots: Option<SnapshotOptions>,
    pub trace_fixtures: Option<TraceFixtureOptions>,
}

#[derive(Debug, Clone)]
pub struct SnapshotOptions {
    pub root: PathBuf,
    pub update: bool,
}

#[derive(Debug, Clone)]
pub struct TraceFixtureOptions {
    pub root: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestExecution {
    pub name: String,
    pub assertions: Vec<TestAssertionExecution>,
    pub setup_error: Option<String>,
}

impl TestExecution {
    pub fn passed(&self) -> bool {
        self.setup_error.is_none()
            && self
                .assertions
                .iter()
                .all(|assertion| {
                    matches!(
                        assertion.status,
                        TestAssertionStatus::Passed | TestAssertionStatus::Updated
                    )
                })
    }

    /// The eval's score (B49): the mean of its assertions' scores, or 0
    /// when its setup failed. An eval with no assertions scores 1.
    pub fn score(&self) -> f64 {
        if self.setup_error.is_some() {
            return 0.0;
        }
        if self.assertions.is_empty() {
            return 1.0;
        }
        self.assertions.iter().map(TestAssertionExecution::score).sum::<f64>() / self.assertions.len() as f64
    }

    pub fn updated_snapshot_count(&self) -> usize {
        self.assertions
            .iter()
            .filter(|assertion| assertion.status == TestAssertionStatus::Updated)
            .count()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestAssertionExecution {
    pub label: String,
    pub status: TestAssertionStatus,
    pub message: Option<String>,
    /// What the assertion measured, from 0 to 1, when it measures more
    /// than pass or fail: the share of runs that passed `with confidence
    /// P over N runs`, or the score `assert similar` and `assert judged`
    /// found. An eval's score is read from it (B49).
    pub measured: Option<f64>,
}

impl TestAssertionExecution {
    /// The assertion's score, from 0 to 1: what it measured, when it
    /// measures something, or 1 when it passed and 0 when it did not.
    pub fn score(&self) -> f64 {
        let passed = matches!(self.status, TestAssertionStatus::Passed | TestAssertionStatus::Updated);
        self.measured.unwrap_or(if passed { 1.0 } else { 0.0 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestAssertionStatus {
    Passed,
    Updated,
    Failed,
    Error,
    Unsupported,
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ir::{lower, IrFile};
    use corvid_resolve::resolve;
    use corvid_runtime::Runtime;
    use corvid_syntax::{lex, parse_file};
    use corvid_types::typecheck;

    fn lower_src(src: &str) -> IrFile {
        let tokens = lex(src).expect("lex");
        let (file, parse_errors) = parse_file(&tokens);
        assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
        let resolved = resolve(&file);
        assert!(
            resolved.errors.is_empty(),
            "resolve errors: {:?}",
            resolved.errors
        );
        let checked = typecheck(&file, &resolved);
        assert!(
            checked.errors.is_empty(),
            "type errors: {:?}",
            checked.errors
        );
        lower(&file, &resolved, &checked)
    }

    #[tokio::test]
    async fn fixtures_and_mocks_execute_inside_test_runner() {
        let ir = lower_src(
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
        );
        let runtime = Runtime::builder().build();
        let results = run_all_tests(&ir, &runtime).await;
        assert_eq!(results.len(), 1);
        assert!(results[0].passed(), "result: {:?}", results[0]);
    }
}

/// An error as a test report words it: what went wrong, without the
/// `[start..end]` byte positions an interpreter error prints first. The
/// report already quotes the assertion that failed, and a reader of
/// "[2321..2366] prompt `triage` has no recorded answer" cannot turn two
/// byte offsets into a place in their file.
fn in_a_report(error: &InterpError) -> String {
    error.kind.to_string()
}
