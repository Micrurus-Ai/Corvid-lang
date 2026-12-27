//! A program compiled from a string, with no file, through the compiler's
//! library entry points. Until 2026-12-17 a program that imported `std:ui`
//! was refused there with "qualified type `ui.View` requires cross-file
//! resolution, which is not yet implemented". Imports are implemented: a
//! `std:` import names the standard library bundled with the compiler and
//! needs no file, and a relative import says that it needs one.

use corvid_driver::{compile, compile_to_ir};

const USES_THE_STANDARD_LIBRARY: &str = r#"import "std:ui" as ui

agent greeting(name: String) -> ui.View:
    return ui.text(name)
"#;

const USES_A_FILE_BESIDE_IT: &str = r#"import "./helpers" as helpers

calc twice(x: helpers.Amount) -> Int:
    return 2
"#;

fn errors(source: &str) -> Vec<(&'static str, String, Option<String>)> {
    compile(source).diagnostics.into_iter().map(|d| (d.code, d.message, d.hint)).collect()
}

#[test]
fn a_standard_library_import_compiles_with_no_file() {
    let errors = errors(USES_THE_STANDARD_LIBRARY);
    assert!(errors.is_empty(), "{errors:#?}");
    let ir = compile_to_ir(USES_THE_STANDARD_LIBRARY).unwrap_or_else(|diagnostics| {
        panic!("{:#?}", diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>())
    });
    assert!(ir.agents.iter().any(|agent| agent.name == "greeting"), "the program's agent is in its IR");
}

#[test]
fn a_relative_import_with_no_file_says_the_program_needs_its_file() {
    let errors = errors(USES_A_FILE_BESIDE_IT);
    let needs_a_file = errors
        .iter()
        .find(|(code, ..)| *code == "E0343")
        .unwrap_or_else(|| panic!("{errors:#?}"));
    assert_eq!(
        needs_a_file.1,
        "import `./helpers` is found from the folder of the program's file, and this source was compiled with no file"
    );
    assert!(needs_a_file.2.as_deref().is_some_and(|hint| hint.contains("a `std:` import needs no file")), "{errors:#?}");
    assert!(
        errors.iter().all(|(_, message, _)| !message.contains("not yet implemented")),
        "{errors:#?}"
    );

    let ir_errors = compile_to_ir(USES_A_FILE_BESIDE_IT).err().expect("a relative import with no file is refused");
    assert!(ir_errors.iter().any(|d| d.code == "E0343"), "{:#?}", ir_errors.iter().map(|d| &d.message).collect::<Vec<_>>());
}

/// The descriptor of a program's AI-safety surface is checked from a
/// string too, and reads the standard library as `compile` does.
#[test]
fn a_standard_library_import_gives_a_descriptor_with_no_file() {
    // The descriptor lists what a host can call: an exported agent.
    let source = format!("{USES_THE_STANDARD_LIBRARY}\npub extern \"c\"\nagent double(n: Int) -> Int:\n    return n * 2\n");
    let abi = corvid_driver::compile_to_abi_with_config(&source, "app.cor", "2026-12-18T00:00:00Z", None)
        .unwrap_or_else(|diagnostics| panic!("{:#?}", diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()));
    assert!(abi.agents.iter().any(|agent| agent.name == "double"), "the exported agent is described");
}

/// A file of a revision that imports the standard library keeps its agents
/// in the effect diff's snapshot; it was dropped, as if it did not compile.
#[test]
fn a_file_that_imports_the_standard_library_is_in_the_effect_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.cor"), USES_THE_STANDARD_LIBRARY).unwrap();
    let snapshot = corvid_driver::snapshot_revision(dir.path()).unwrap();
    assert!(snapshot.agents.contains_key("greeting"), "{:?}", snapshot.agents.keys().collect::<Vec<_>>());
}

const REPEATED_USES: &str = r#"import "./missing" as rates

calc total(a: rates.Amount, b: rates.Amount) -> Int:
    return 0
"#;

#[test]
fn an_import_needing_a_file_is_reported_once_for_all_uses() {
    let found = errors(REPEATED_USES);
    assert_eq!(found.iter().map(|d| d.0).collect::<Vec<_>>(), ["E0343"], "{found:?}");
    let found = compile_to_ir(REPEATED_USES).unwrap_err();
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0343"], "{found:?}");
}

#[test]
fn a_missing_file_only_explains_its_own_alias() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    let check = |text: &str| {
        std::fs::write(&path, text).unwrap();
        corvid_driver::compile_to_ir_with_config_at_path(text, &path, None).unwrap_err()
    };
    let found = check(REPEATED_USES);
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0330"], "{found:?}");
    assert!(found[0].message.contains("./missing"));
    let found = check(&REPEATED_USES.replace("b: rates.", "b: other."));
    let unknown: Vec<_> = found.iter().filter(|d| d.code == "E0304").collect();
    assert_eq!(unknown.len(), 1, "{found:?}");
    assert!(unknown[0].message.contains("`other`"), "{found:?}");
    assert_eq!(found.iter().filter(|d| d.code == "E0330").count(), 1);
}

#[test]
fn a_missing_import_in_a_child_module_is_reported_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(dir.path().join("child.cor"), REPEATED_USES).unwrap();
    let source = "import \"./child\" as child\n\nagent main() -> Int:\n    return 0\n";
    std::fs::write(&path, source).unwrap();
    let found = corvid_driver::compile_to_ir_with_config_at_path(source, &path, None).unwrap_err();
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0330"], "{found:?}");
}

/// `other` is never imported. The author is told once, by the error that
/// names the import statements, never also "undefined name `other`"; a
/// name that is undefined for its own reason is still reported.
const AN_ALIAS_NEVER_IMPORTED: &str = r#"import "std:ui" as ui

calc total(a: other.Amount) -> Int:
    return nowhere
"#;

fn codes_about(found: &[(&'static str, String)], name: &str) -> Vec<&'static str> {
    found.iter().filter(|(_, message)| message.contains(&format!("`{name}`"))).map(|(code, _)| *code).collect()
}

fn assert_alias_reported_once(found: &[(&'static str, String)]) {
    assert_eq!(codes_about(found, "other"), ["E0304"], "{found:#?}");
    assert_eq!(codes_about(found, "nowhere"), ["E0301"], "{found:#?}");
}

#[test]
fn an_alias_never_imported_is_reported_once_in_text() {
    let found: Vec<_> = errors(AN_ALIAS_NEVER_IMPORTED).into_iter().map(|(code, message, _)| (code, message)).collect();
    assert_alias_reported_once(&found);
    let without_imports = AN_ALIAS_NEVER_IMPORTED.replace("import \"std:ui\" as ui\n", "");
    let found: Vec<_> = errors(&without_imports).into_iter().map(|(code, message, _)| (code, message)).collect();
    assert_alias_reported_once(&found);
}

#[test]
fn an_alias_never_imported_is_reported_once_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    let check = |text: &str| -> Vec<(&'static str, String)> {
        std::fs::write(&path, text).unwrap();
        corvid_driver::compile_to_ir_with_config_at_path(text, &path, None)
            .unwrap_err()
            .into_iter()
            .map(|d| (d.code, d.message))
            .collect()
    };
    assert_alias_reported_once(&check(AN_ALIAS_NEVER_IMPORTED));
    assert_alias_reported_once(&check(&AN_ALIAS_NEVER_IMPORTED.replace("import \"std:ui\" as ui\n", "")));
    // A name that is declared, but is not an import, is not an alias either.
    let local = AN_ALIAS_NEVER_IMPORTED.replace("other.Amount", "total.Amount");
    assert_eq!(codes_about(&check(&local), "total"), ["E0304"]);
}

/// The same alias, never imported, where only an import can stand: a
/// variant used as a value, a variant built with fields, a constant, a
/// variant in a pattern, and the module of a mock. Each is reported once,
/// by the error that names the import to add, never also as "undefined
/// name `other`"; a name undefined for its own reason still is.
const ALIAS_ONLY_USES: [(&str, &str); 5] = [
    ("a variant", "calc total(x: Int) -> Int:\n    shade = other.Red\n    return nowhere\n"),
    ("a variant with fields", "calc total(x: Int) -> Int:\n    shade = other.Shade(x)\n    return nowhere\n"),
    ("a constant", "calc total(x: Int) -> Int:\n    return other.LIMIT + nowhere\n"),
    (
        "a variant in a pattern",
        "calc total(x: Int) -> Int:\n    return match x:\n        other.Red -> 1\n        _ -> nowhere\n",
    ),
    ("the module of a mock", "mock other.lookup(id: String) -> String:\n    return nowhere\n"),
];

fn with_an_unrelated_import(body: &str) -> String {
    format!("import \"std:ui\" as ui\n\n{body}")
}

/// Every use, with and without an unrelated import in the file; every
/// case that is wrong is named at once.
fn assert_each_alias_use_reported_once(mut check: impl FnMut(&str) -> Vec<(&'static str, String)>) {
    let mut wrong = Vec::new();
    for (what, body) in ALIAS_ONLY_USES {
        for source in [body.to_string(), with_an_unrelated_import(body)] {
            let found = check(&source);
            if codes_about(&found, "other") != ["E0304"] || codes_about(&found, "nowhere") != ["E0301"] {
                wrong.push(format!("{what}:\n{source}{found:#?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn an_alias_never_imported_in_an_expression_is_reported_once_in_text() {
    assert_each_alias_use_reported_once(|source| {
        errors(source).into_iter().map(|(code, message, _)| (code, message)).collect()
    });
}

#[test]
fn an_alias_never_imported_in_an_expression_is_reported_once_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    let check = |text: &str| -> Vec<(&'static str, String)> {
        std::fs::write(&path, text).unwrap();
        corvid_driver::compile_to_ir_with_config_at_path(text, &path, None)
            .unwrap_err()
            .into_iter()
            .map(|d| (d.code, d.message))
            .collect()
    };
    assert_each_alias_use_reported_once(check);
}

/// `other.thing(x)` and `point.area()` read the same whether the name
/// before the dot was meant as a module or a value, so the name declared
/// nowhere is reported once, as undefined, and the help names the import
/// too. `point.x` reads a field, so it is a plain undefined name.
#[test]
fn a_lowercase_member_of_a_name_declared_nowhere_is_one_undefined_name() {
    let calls = [
        ("other", "calc total(x: Int) -> Int:\n    return other.thing(x) + nowhere\n"),
        ("point", "calc total(x: Int) -> Int:\n    return point.area() + nowhere\n"),
    ];
    for (name, body) in calls {
        for source in [body.to_string(), with_an_unrelated_import(body)] {
            let found = errors(&source);
            let about: Vec<_> = found.iter().filter(|(_, message, _)| message.contains(&format!("`{name}`"))).collect();
            assert_eq!(about.len(), 1, "{source}\n{found:#?}");
            assert_eq!(about[0].0, "E0301", "{source}\n{found:#?}");
            let import = format!("add `import \"./path\" as {name}` at the top of the file");
            assert!(about[0].2.as_deref().is_some_and(|hint| hint.contains(&import)), "{source}\n{found:#?}");
            assert_eq!(found.iter().filter(|(_, message, _)| message.contains("`nowhere`")).count(), 1, "{found:#?}");
        }
    }
    let found = errors("calc total(x: Int) -> Int:\n    return point.x\n");
    assert_eq!(found, [("E0301", "undefined name `point`".to_string(), None)], "{found:#?}");
}

/// An alias whose import failed is explained by the import's own error,
/// never again where it is used.
#[test]
fn an_alias_whose_import_failed_is_not_reported_again_in_an_expression() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    let source = "import \"./missing\" as rates\n\ncalc total(x: Int) -> Int:\n    shade = rates.Red\n    return rates.thing(x) + rates.LIMIT\n";
    std::fs::write(&path, source).unwrap();
    let found = corvid_driver::compile_to_ir_with_config_at_path(source, &path, None).unwrap_err();
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0330"], "{found:?}");
}
