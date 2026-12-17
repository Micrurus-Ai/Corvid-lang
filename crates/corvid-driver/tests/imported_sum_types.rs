//! A sum type imported with `use` brings its variants: the importing
//! file builds them and matches them as the declaring file does, and a
//! `match` over the type is checked for exhaustiveness across the files
//! (market readiness, items 2 and 3; proposal "An imported sum type's
//! variants").

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime, Runtime, Value};
use std::path::Path;

const COLORS: &str = "public type Color:\n    | Red\n    | Blue\n    | Shade(n: Int)\n\npublic calc blue() -> Color:\n    return Blue\n\npublic calc shade(n: Int) -> Color:\n    return Shade(n)\n";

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

/// The program of the report: it answered `red,red`, then (after item 1)
/// did not compile. `Red` is now the imported type's variant.
#[tokio::test]
async fn a_unit_variant_of_an_imported_type_tests_for_that_variant() {
    let dir = project();
    let main = "import \"./lib\" use Color, shade, blue\n\ncalc name(c: Color) -> String:\n    return match c:\n        Red -> \"red\"\n        _ -> \"other\"\n\nagent main() -> String:\n    return name(blue()) + \",\" + name(shade(4)) + \",\" + name(Red)\n";
    assert_eq!(text(dir.path(), main).await, "other,other,red");
}

/// Built and matched in the importing file, payload included, with every
/// variant named and no catch-all.
#[tokio::test]
async fn imported_variants_are_built_and_matched_with_their_payload() {
    let dir = project();
    let main = "import \"./lib\" use Color\n\ncalc describe(c: Color) -> String:\n    return match c:\n        Red -> \"red\"\n        Blue -> \"blue\"\n        Shade(n) -> \"shade \" + n.to_string()\n\nagent main() -> String:\n    return describe(Shade(3)) + \",\" + describe(Blue) + \",\" + describe(Red)\n";
    assert_eq!(text(dir.path(), main).await, "shade 3,blue,red");
}

/// A variant added in the declaring file makes a `match` in another file
/// incomplete at compile time.
#[test]
fn a_match_over_an_imported_type_must_cover_its_variants() {
    let dir = project();
    let main = "import \"./lib\" use Color\n\ncalc describe(c: Color) -> String:\n    return match c:\n        Red -> \"red\"\n        Shade(n) -> \"shade\"\n\nagent main() -> String:\n    return describe(Red)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|e| e.contains("Blue")), "the missing variant is named: {found:#?}");
}

/// What a variant carries is checked against its declaration in the
/// other file.
#[test]
fn an_imported_variant_checks_its_payload() {
    let dir = project();
    let wrong_type = "import \"./lib\" use Color\n\nagent main() -> Color:\n    return Shade(\"three\")\n";
    assert!(!errors(dir.path(), wrong_type).is_empty(), "a String is not the Int `Shade` carries");
    let wrong_count = "import \"./lib\" use Color\n\nagent main() -> Color:\n    return Shade(1, 2)\n";
    assert!(!errors(dir.path(), wrong_count).is_empty(), "`Shade` carries one value");
    let misspelled = "import \"./lib\" use Color\n\ncalc f(c: Color) -> Int:\n    return match c:\n        Redd -> 1\n        _ -> 0\n\nagent main() -> Int:\n    return f(Red)\n";
    let found = errors(dir.path(), misspelled);
    assert!(found.iter().any(|e| e.starts_with("[E0328]") && e.contains("did you mean `Red`?")), "{found:#?}");
}

/// `use Color as Hue` renames the type; its variants keep their names.
#[tokio::test]
async fn renaming_the_type_keeps_its_variants() {
    let dir = project();
    let main = "import \"./lib\" use Color as Hue\n\ncalc warm(c: Hue) -> String:\n    return match c:\n        Red -> \"warm\"\n        _ -> \"cool\"\n\nagent main() -> String:\n    return warm(Red) + \",\" + warm(Blue)\n";
    assert_eq!(text(dir.path(), main).await, "warm,cool");
}

/// A name two sides bring is refused at the import, naming both.
#[test]
fn a_variant_name_two_sides_bring_is_refused_at_the_import() {
    let dir = project();
    std::fs::write(dir.path().join("signals.cor"), "public type Light:\n    | Red\n    | Green\n").unwrap();
    let two_types = "import \"./lib\" use Color\nimport \"./signals\" use Light\n\nagent main() -> Int:\n    return 1\n";
    let found = errors(dir.path(), two_types);
    assert!(found.iter().any(|e| e.starts_with("[E0329]") && e.contains("`Red`") && e.contains("Color")), "{found:#?}");

    let local = "import \"./lib\" use Color\n\ntype Alarm:\n    | Red\n    | Quiet\n\nagent main() -> Int:\n    return 1\n";
    let found = errors(dir.path(), local);
    assert!(found.iter().any(|e| e.starts_with("[E0329]") && e.contains("declared in this file")), "{found:#?}");
}

/// A module that imports the type from another module has its variants
/// too, so the rule holds at every level of a project.
#[tokio::test]
async fn a_module_that_imports_the_type_has_its_variants() {
    let dir = project();
    std::fs::write(
        dir.path().join("paint.cor"),
        "import \"./lib\" use Color\n\npublic calc darker(c: Color) -> Color:\n    return match c:\n        Shade(n) -> Shade(n + 1)\n        _ -> Shade(1)\n\npublic calc depth(c: Color) -> Int:\n    return match c:\n        Shade(n) -> n\n        Red -> 0\n        Blue -> 0\n",
    )
    .unwrap();
    let main = "import \"./lib\" use Color\nimport \"./paint\" use darker, depth\n\nagent main() -> String:\n    return depth(darker(Shade(4))).to_string() + \",\" + depth(darker(Red)).to_string()\n";
    assert_eq!(text(dir.path(), main).await, "5,1");
}

/// `Color.Blue` is not a form (market readiness, item 3): it passed the
/// checker and then failed on both tiers. It is refused with what to
/// write, for an imported type and for one of this file, with or without
/// a payload.
#[test]
fn a_variant_written_through_its_type_is_refused_with_what_to_write() {
    let dir = project();
    let imported = "import \"./lib\" use Color\n\nagent main() -> Color:\n    return Color.Blue\n";
    let found = errors(dir.path(), imported);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0265]") && found[0].contains("`Color.Blue`") && found[0].contains("write `Blue`"), "{found:#?}");

    let payload = "import \"./lib\" use Color\n\nagent main() -> Color:\n    return Color.Shade(3)\n";
    let found = errors(dir.path(), payload);
    assert!(found.iter().any(|e| e.starts_with("[E0265]") && e.contains("write `Shade(...)`")), "{found:#?}");

    let local = "type Light:\n    | On\n    | Off\n\nagent main() -> Light:\n    return Light.On\n";
    let found = errors(dir.path(), local);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0265]") && found[0].contains("write `On`"), "{found:#?}");
}

/// A type's own methods are still called through its name, and an
/// imported type's name alone is not a value.
#[test]
fn a_types_name_still_calls_its_methods_and_is_not_a_value() {
    let dir = project();
    std::fs::write(dir.path().join("models.cor"), "public type Note:\n    text: String\n").unwrap();
    let method = "import \"./models\" use Note\n\nagent main() -> String:\n    return match Note.from_json(\"{}\"):\n        Ok(note) -> note.text\n        Err(problem) -> problem.message\n";
    assert_eq!(errors(dir.path(), method), Vec::<String>::new());
    let bare = "import \"./lib\" use Color\n\nagent main() -> Int:\n    x = Color\n    return 1\n";
    let found = errors(dir.path(), bare);
    assert!(found.iter().any(|e| e.starts_with("[E0205]")), "{found:#?}");
}
