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
