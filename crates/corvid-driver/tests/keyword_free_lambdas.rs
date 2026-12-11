//! A lambda is written without a keyword: `x -> x + 1`, `(a, b) -> a + b`
//! (pure functions as a headline, Phase 1; proposal "`calc` in place of
//! `fn`, and lambdas without a keyword"). `fn (x) -> ...`, the spelling
//! before it, compiles with the warning `W0212` for the period `docs/stability.md` gives.

use corvid_driver::{analyze_with_config_at_path, compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;
use std::path::Path;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(found) => found.into_iter().map(|d| d.message).collect(),
    }
}

async fn int(source: &str) -> i64 {
    let ir = compile_to_ir(source).unwrap_or_else(|d| panic!("{source}\n{:#?}", d.iter().map(|d| &d.message).collect::<Vec<_>>()));
    match run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("runs") {
        Value::Int(n) => n,
        other => panic!("an Int, got {other:?}"),
    }
}

/// The four forms, each doing what the `fn` form does.
#[tokio::test]
async fn every_lambda_form_runs() {
    let body = |one: &str, two: &str, none: &str, typed: &str| {
        format!(
            "agent main() -> Int:\n    xs = [1, 2, 3]\n    doubled = xs.map({one})\n    total = doubled.fold(0, {two})\n    constant = {none}\n    add: (Int) -> Int = {typed}\n    return total + constant() + add(1)\n"
        )
    };
    let new = body("x -> x * 2", "(sum, x) -> sum + x", "() -> 30", "(n: Int) -> n + 100");
    let old = body("fn (x) -> x * 2", "fn (sum, x) -> sum + x", "fn () -> 30", "fn (n: Int) -> n + 100");
    assert_eq!(int(&new).await, 12 + 30 + 101);
    assert_eq!(int(&old).await, 12 + 30 + 101);
}

/// A lambda captures a local, takes a generic type in its annotation,
/// and nests: the body of one may be another.
#[tokio::test]
async fn a_lambda_captures_nests_and_takes_generic_annotations() {
    let source = "agent main() -> Int:\n    base = 10\n    add = (n: Int) -> n + base\n    first = (items: List<Int>, fallback: Int) -> items.fold(fallback, (sum, x) -> sum + x)\n    adder = a -> (b -> a + b)\n    return add(1) + first([1, 2], 3) + adder(4)(5)\n";
    assert_eq!(int(source).await, 11 + 6 + 9);
}

/// Every existing use of `->` keeps its meaning. In a guard the arrow
/// ends the guard; after `try ... else` a name and an arrow bind the
/// failure; a parenthesised expression before an arm's arrow is not a
/// lambda's parameter list.
#[tokio::test]
async fn an_arrow_that_already_means_something_still_means_it() {
    let source = "type Level:\n    | Low\n    | High(n: Int)\n\ncalc pick(level: Level, ready: Bool) -> Int:\n    return match level:\n        Low if ready -> 1\n        Low if (ready) -> 2\n        Low -> 3\n        High(n) if n > 5 -> n\n        High(n) -> 0\n\nagent main() -> Int:\n    return pick(Low, true) * 100 + pick(Low, false) * 10 + pick(High(7), false)\n";
    assert_eq!(int(source).await, 100 + 30 + 7);
}

/// In a guard, and as an arm's result, a lambda is written in
/// parentheses and works; brackets of a call free it without them.
#[tokio::test]
async fn a_lambda_in_a_match_arm_is_parenthesised() {
    let source = "type Level:\n    | Low\n    | High\n\ncalc scale(level: Level, xs: List<Int>) -> Int:\n    step = match level:\n        Low if xs.any(x -> x > 2) -> (x -> x + 1)\n        Low -> (x -> x)\n        High -> ((x) -> x * 10)\n    return match level:\n        Low -> xs.map(x -> step(x)).fold(0, (sum, x) -> sum + x)\n        High -> step(xs.length())\n\nagent main() -> Int:\n    return scale(Low, [1, 2, 3]) * 100 + scale(High, [1, 2, 3])\n";
    assert_eq!(int(source).await, 9 * 100 + 30);
}

/// A lambda as an arm's result or an `else` value without parentheses
/// reads two ways, so it is an error that says what to write.
#[test]
fn a_bare_lambda_where_it_reads_two_ways_is_an_error_that_says_so() {
    let arm = errors("type Level:\n    | Low\n    | High\n\ncalc step(level: Level) -> (Int) -> Int:\n    return match level:\n        Low -> x -> x + 1\n        High -> (x -> x)\n\nagent main() -> Int:\n    return step(Low)(1)\n");
    assert!(arm.iter().any(|m| m.contains("a match arm's result") && m.contains("`(x -> ...)`")), "{arm:#?}");

    let fallback = errors("tool risky() -> Int\n\nagent main() -> Int:\n    value = try risky() else x -> 0\n    return value\n");
    // `else x -> 0` is the binding form it always was.
    assert_eq!(fallback, Vec::<String>::new(), "{fallback:#?}");
    let fallback = errors("tool make() -> (Int) -> Int\n\nagent main() -> Int:\n    f = try make() else failure -> x -> 0\n    return f(1)\n");
    assert!(fallback.iter().any(|m| m.contains("the `else` value of a `try`")), "{fallback:#?}");
}

/// The old spelling warns once per lambda, at its keyword; the new one
/// does not.
#[test]
fn the_fn_lambda_is_accepted_with_a_warning() {
    let warnings = |source: &str| -> Vec<String> {
        let result = analyze_with_config_at_path(source, Path::new("main.cor"), None);
        assert!(result.ok(), "{:#?}", result.diagnostics);
        result.warnings.into_iter().map(|w| format!("[{}] {} @{}", w.code, w.message, &source[w.span.start..w.span.end])).collect()
    };
    assert_eq!(warnings("agent main() -> Int:\n    return [1, 2].map(x -> x * 2).fold(0, (sum, x) -> sum + x)\n"), Vec::<String>::new());
    assert_eq!(
        warnings("agent main() -> Int:\n    return [1, 2].map(fn (x) -> x * 2).fold(0, (sum, x) -> sum + x)\n"),
        vec!["[W0212] a lambda is written without `fn` now: `x -> ...` or `(a, b) -> ...` @fn".to_string()]
    );
}
