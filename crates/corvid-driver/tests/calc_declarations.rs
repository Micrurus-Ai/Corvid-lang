//! `calc` declares a function that only computes (pure functions as a
//! headline, Phase 1; proposal "`calc` in place of `fn`, and lambdas
//! without a keyword"). `fn`, the spelling before it, compiles for one
//! release with the warning `W0211`.

use corvid_driver::{analyze_with_config_at_path, compile_to_ir, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;
use std::path::Path;

fn warnings(source: &str) -> Vec<String> {
    let result = analyze_with_config_at_path(source, Path::new("main.cor"), None);
    assert!(result.ok(), "{:#?}", result.diagnostics);
    result.warnings.into_iter().map(|w| format!("[{}] {}", w.code, w.message)).collect()
}

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(found) => found.into_iter().map(|d| d.message).collect(),
    }
}

async fn int(source: &str) -> i64 {
    let ir = compile_to_ir(source).unwrap_or_else(|d| panic!("{:#?}", d.iter().map(|d| &d.message).collect::<Vec<_>>()));
    match run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("runs") {
        Value::Int(n) => n,
        other => panic!("an Int, got {other:?}"),
    }
}

/// The two spellings declare the same function, and a calc calls a calc.
#[tokio::test]
async fn calc_and_fn_declare_the_same_function() {
    let program = |keyword: &str| {
        format!("{keyword} doubled(n: Int) -> Int:\n    return n * 2\n\n{keyword} quadrupled(n: Int) -> Int:\n    return doubled(doubled(n))\n\nagent main() -> Int:\n    return quadrupled(5) + doubled(1)\n")
    };
    assert_eq!(int(&program("calc")).await, 22);
    assert_eq!(int(&program("fn")).await, 22);
}

/// `calc` gives no warning; each `fn` gives one, at the keyword, naming
/// what to write.
#[test]
fn fn_is_accepted_with_a_warning_that_says_what_to_write() {
    assert_eq!(warnings("calc doubled(n: Int) -> Int:\n    return n * 2\n\nagent main() -> Int:\n    return doubled(1)\n"), Vec::<String>::new());

    let source = "fn doubled(n: Int) -> Int:\n    return n * 2\n\npublic fn tripled(n: Int) -> Int:\n    return n * 3\n\nagent main() -> Int:\n    return doubled(1) + tripled(1)\n";
    assert_eq!(
        warnings(source),
        vec!["[W0211] `fn` is now `calc`: write `calc doubled`".to_string(), "[W0211] `fn` is now `calc`: write `calc tripled`".to_string()]
    );
    // The warning points at the keyword.
    let result = analyze_with_config_at_path(source, Path::new("main.cor"), None);
    let at: Vec<&str> = result.warnings.iter().map(|w| &source[w.span.start..w.span.end]).collect();
    assert_eq!(at, ["fn", "fn"]);
}

/// A declaration the compiler writes for a `component` or a `browser
/// callback` is a `calc`: the author wrote no `fn`, so no `W0211` asks them
/// to rewrite one. Each gave the warning at the author's line.
#[test]
fn a_component_and_a_browser_callback_give_no_fn_warning() {
    let component = "component ReadingCounter:\n    state pages_read = 0\n\n    text(\"Pages read: {pages_read}\")\n\n    button(\"Read one page\") on click:\n        pages_read += 1\n";
    assert_eq!(warnings(component), Vec::<String>::new());
    let callback = "browser callback add_pages(current: Int) -> Int:\n    return current + 1\n";
    assert_eq!(warnings(callback), Vec::<String>::new());
}

/// `calc` is a keyword only where a declaration starts: it is still a
/// name for a local, a parameter, a field and a function.
#[tokio::test]
async fn calc_is_still_an_ordinary_name() {
    let source = "type Sheet:\n    calc: Int\n\ncalc calc(calc: Int) -> Int:\n    return calc + 1\n\nagent held() -> Int:\n    calc = 1\n    return calc\n\nagent main() -> Int:\n    sheet = Sheet(40)\n    return calc(sheet.calc) + held()\n";
    assert_eq!(int(source).await, 42);
}

/// A calc is checked pure as an `fn` was, and the message names it by
/// the new keyword whichever way it was declared.
#[test]
fn a_calc_must_only_compute() {
    for keyword in ["calc", "fn"] {
        let found = errors(&format!(
            "prompt ask(q: String) -> String:\n    \"Answer {{q}}\"\n\n{keyword} helper(q: String) -> String:\n    return ask(q)\n\nagent main() -> String:\n    return helper(\"x\")\n"
        ));
        assert!(found.iter().any(|message| message.starts_with("`calc helper` must be effect-free")), "{keyword}: {found:#?}");
    }
}

/// `public calc` and `public(package) calc` export a calc to another
/// file, as the `fn` forms do.
#[tokio::test]
async fn a_public_calc_is_imported_and_called() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("maths.cor"), "public calc doubled(n: Int) -> Int:\n    return n * 2\n\npublic(package) calc tripled(n: Int) -> Int:\n    return n * 3\n").unwrap();
    let main = "import \"./maths\" use doubled, tripled\n\nagent main() -> Int:\n    return doubled(4) + tripled(2)\n";
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{:#?}", d.iter().map(|d| &d.message).collect::<Vec<_>>()));
    match run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build()).await.expect("runs") {
        Value::Int(n) => assert_eq!(n, 14),
        other => panic!("an Int, got {other:?}"),
    }
}
