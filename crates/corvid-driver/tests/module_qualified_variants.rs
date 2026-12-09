//! A module imported whole (`import "./lib" as lib`) brings its sum
//! types' variants under its alias: `lib.Red` and `lib.Shade(3)` build
//! them, and the same two forms test for them in a `match`, checked for
//! exhaustiveness across the files (market readiness, item 2; proposal
//! "An imported sum type's variants", the module form).

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime, Runtime, Value};
use std::path::Path;

const COLORS: &str = "public type Color:\n    | Red\n    | Blue\n    | Shade(n: Int)\n\ntype Hidden:\n    | Secret\n    | Open\n\npublic fn blue() -> Color:\n    return Blue\n";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("lib.cor"), COLORS).expect("write lib");
    dir
}

fn errors(dir: &Path, main: &str) -> Vec<String> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

async fn text(dir: &Path, main: &str) -> String {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    let ir = compile_to_ir_with_config_at_path(main, &path, None)
        .unwrap_or_else(|d| panic!("{:#?}", d.iter().map(|d| &d.message).collect::<Vec<_>>()));
    match run_ir_with_runtime(&ir, None, vec![], &Runtime::builder().build()).await.expect("runs") {
        Value::String(text) => text.to_string(),
        other => panic!("a String, got {other:?}"),
    }
}

const DESCRIBE: &str = "import \"./lib\" as lib\n\nfn describe(c: lib.Color) -> String:\n    return match c:\n        lib.Red -> \"red\"\n        lib.Blue -> \"blue\"\n        lib.Shade(n) -> \"shade \" + n.to_string()\n\n";

/// Built and matched through the module, payload included, with every
/// variant named and no catch-all. Each of these lines was once
/// "declaration `Red` ... is private" or a parse error.
#[tokio::test]
async fn variants_are_built_and_matched_through_the_module() {
    let dir = project();
    let main = format!("{DESCRIBE}agent main() -> String:\n    return describe(lib.Shade(3)) + \",\" + describe(lib.Blue) + \",\" + describe(lib.Red) + \",\" + describe(lib.blue())\n");
    assert_eq!(text(dir.path(), &main).await, "shade 3,blue,red,blue");
}

/// A module-qualified variant nests inside another pattern and takes
/// patterns for its own fields.
#[tokio::test]
async fn a_module_variant_nests_in_other_patterns() {
    let dir = project();
    let main = "import \"./lib\" as lib\n\nfn pick(c: Option<lib.Color>) -> String:\n    return match c:\n        Some(lib.Shade(0)) -> \"black\"\n        Some(lib.Shade(n)) -> n.to_string()\n        Some(lib.Red) -> \"red\"\n        Some(_) -> \"other\"\n        None -> \"none\"\n\nagent main() -> String:\n    return pick(Some(lib.Shade(0))) + \",\" + pick(Some(lib.Shade(9))) + \",\" + pick(Some(lib.Red)) + \",\" + pick(Some(lib.Blue)) + \",\" + pick(None)\n";
    assert_eq!(text(dir.path(), main).await, "black,9,red,other,none");
}

/// A module that imports another through an alias uses the form in its
/// own body, and a third file runs it.
#[tokio::test]
async fn a_module_uses_the_form_on_its_own_import() {
    let dir = project();
    std::fs::write(dir.path().join("mid.cor"), "import \"./lib\" as lib\n\nfn color(n: Int) -> lib.Color:\n    if n > 0:\n        return lib.Shade(n)\n    return lib.Red\n\npublic fn label(n: Int) -> String:\n    return match color(n):\n        lib.Shade(k) -> \"shade \" + k.to_string()\n        lib.Red -> \"red\"\n        lib.Blue -> \"blue\"\n").expect("write mid");
    let main = "import \"./mid\" as mid\n\nagent main() -> String:\n    return mid.label(2) + \",\" + mid.label(0)\n";
    assert_eq!(text(dir.path(), main).await, "shade 2,red");
}

/// A variant left out of a `match` written through the module is a
/// compile error that names it.
#[test]
fn a_match_through_the_module_must_cover_every_variant() {
    let dir = project();
    let main = "import \"./lib\" as lib\n\nfn name(c: lib.Color) -> String:\n    return match c:\n        lib.Red -> \"red\"\n        lib.Shade(n) -> \"shade\"\n\nagent main() -> String:\n    return name(lib.Red)\n";
    let found = errors(dir.path(), main);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("Blue"), "{found:#?}");
}

/// What the module does not have is named for what it is.
#[test]
fn a_name_the_module_cannot_give_is_refused_by_name() {
    let dir = project();
    let with_arm = |arm: &str| format!("import \"./lib\" as lib\n\nfn name(c: lib.Color) -> String:\n    return match c:\n        {arm} -> \"x\"\n        _ -> \"other\"\n\nagent main() -> String:\n    return name(lib.Red)\n");
    // No such variant.
    let found = errors(dir.path(), &with_arm("lib.Green"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0266]") && found[0].contains("`Green`") && found[0].contains("`lib`"), "{found:#?}");
    // No such module.
    let found = errors(dir.path(), &with_arm("colors.Red"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0304]") && found[0].contains("`colors`"), "{found:#?}");
    // A variant of a type the module keeps to itself: the type is what
    // is private, in a pattern and in an expression.
    let found = errors(dir.path(), &with_arm("lib.Secret"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0305]") && found[0].contains("`Hidden`"), "{found:#?}");
    let found = errors(dir.path(), "import \"./lib\" as lib\n\nagent main() -> String:\n    x = lib.Secret\n    return \"\"\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0305]") && found[0].contains("`Hidden`"), "{found:#?}");
}

/// The fields of a variant written through the module are held to its
/// declaration, building it and matching it.
#[test]
fn a_module_variant_is_held_to_its_declaration() {
    let dir = project();
    let body = |line: &str| format!("import \"./lib\" as lib\n\nagent main() -> String:\n    {line}\n    return \"\"\n");
    let found = errors(dir.path(), &body("c = lib.Shade(\"dark\")"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("field `n` of `Shade`"), "{found:#?}");
    let found = errors(dir.path(), &body("c = lib.Shade(1, 2)"));
    assert_eq!(found.len(), 1, "{found:#?}");
    let found = errors(dir.path(), &body("c = lib.Shade"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("`lib.Shade(...)`"), "{found:#?}");
    // A variant of another type than the one matched.
    let found = errors(dir.path(), "import \"./lib\" as lib\n\nagent main() -> String:\n    return match 3:\n        lib.Red -> \"red\"\n        _ -> \"other\"\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("variant pattern"), "{found:#?}");
    // Too many fields in a pattern.
    let found = errors(dir.path(), "import \"./lib\" as lib\n\nagent main() -> String:\n    return match lib.Shade(1):\n        lib.Shade(a, b) -> \"two\"\n        _ -> \"other\"\n");
    assert_eq!(found.len(), 1, "{found:#?}");
}
