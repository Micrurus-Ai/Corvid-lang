//! A capitalized name standing alone in a `match` pattern tests for a
//! variant. One that is not a variant in scope is a compile error and
//! never binds the value: bound, it matched every value, so a misspelled
//! variant, or one from an imported type, gave a wrong answer with no
//! error on either tier (market readiness, item 1).

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::Path;

fn errors(dir: &Path, main: &str) -> Vec<String> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

const COLORS: &str = "type Color:\n    | Red\n    | Blue\n    | Shade(n: Int)\n\n";

#[test]
fn a_misspelled_variant_is_an_error_that_names_the_near_one() {
    let dir = tempfile::tempdir().unwrap();
    let main = format!("{COLORS}fn name(c: Color) -> String:\n    return match c:\n        Redd -> \"red\"\n        _ -> \"other\"\n\nagent main() -> String:\n    return name(Blue)\n");
    let found = errors(dir.path(), &main);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("[E0328]") && found[0].contains("`Redd` is not a variant") && found[0].contains("did you mean `Red`?"), "{found:#?}");
}

/// The program of the report: before, it compiled and answered `red,red`.
#[test]
fn a_variant_of_an_imported_type_is_never_a_catch_all() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("lib.cor"),
        "public type Color:\n    | Red\n    | Blue\n    | Shade(n: Int)\n\npublic fn blue() -> Color:\n    return Blue\n\npublic fn shade(n: Int) -> Color:\n    return Shade(n)\n",
    )
    .unwrap();
    let main = "import \"./lib\" use Color, shade, blue\n\nfn name(c: Color) -> String:\n    return match c:\n        Red -> \"red\"\n        _ -> \"other\"\n\nagent main() -> String:\n    return name(blue()) + \",\" + name(shade(4))\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|e| e.starts_with("[E0328]") && e.contains("`Red` is not a variant")), "{found:#?}");
}

/// What still binds, and what still tests: a lowercase name binds the
/// value, a declared variant tests for it, and `_` matches anything.
#[test]
fn lowercase_names_bind_and_declared_variants_test() {
    let dir = tempfile::tempdir().unwrap();
    let main = format!("{COLORS}fn name(c: Color) -> String:\n    return match c:\n        Red -> \"red\"\n        Shade(depth) -> \"shade\"\n        other -> \"other\"\n\nfn size(n: Option<Int>) -> Int:\n    return match n:\n        None -> 0\n        Some(value) -> value\n\nagent main() -> String:\n    return name(Blue)\n");
    assert_eq!(errors(dir.path(), &main), Vec::<String>::new());
}
