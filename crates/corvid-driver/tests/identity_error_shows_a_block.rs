//! The error that asks for an `identity` block shows the smallest one
//! that compiles and how to try it with no provider account. It used to
//! say only "add an `identity <name>:` block declaring the sign-in
//! providers", and the syntax was in a guide the message did not name.

use corvid_driver::compile_to_ir;
use corvid_types::errors::SMALLEST_IDENTITY_BLOCK;

const NEEDS_SIGN_IN: &str = "
traces: none

server api:
    route GET \"/me\" -> json String requires authenticated:
        return \"hello\"

action greet() -> String requires authenticated:
    return \"hi\"
";

/// The block inside the help, as a person would paste it: its indented
/// lines, moved to the left edge.
fn shown_block() -> String {
    let lines: Vec<&str> = SMALLEST_IDENTITY_BLOCK.lines().filter(|line| line.starts_with("    ")).collect();
    assert!(lines.first().is_some_and(|first| first.trim_start().starts_with("identity ")), "{lines:#?}");
    lines.iter().map(|line| format!("{}\n", &line[4..])).collect()
}

#[test]
fn the_errors_that_ask_for_an_identity_block_show_one() {
    let errors = compile_to_ir(NEEDS_SIGN_IN).expect_err("a route that requires sign-in needs an identity block");
    for code in ["E0704", "E0709"] {
        let error = errors.iter().find(|error| error.code == code).unwrap_or_else(|| panic!("{code} is reported: {errors:#?}"));
        let help = error.hint.as_deref().unwrap_or_default();
        assert!(help.contains(SMALLEST_IDENTITY_BLOCK), "{code}: {help}");
        assert!(help.contains("identity people:") && help.contains("corvid serve --dev-sign-in"), "{code}: {help}");
        // A tester wrote `provider google` in a program that never uses
        // Google, and was not told the provider is left alone on their own
        // computer.
        assert!(help.contains("the provider the block names is never contacted"), "{code}: {help}");
    }
}

/// What the help shows is held to the compiler: pasted into the program
/// that got the error, it compiles.
#[test]
fn the_smallest_identity_block_compiles() {
    let fixed = format!("{}\n{NEEDS_SIGN_IN}", shown_block());
    if let Err(errors) = compile_to_ir(&fixed) {
        panic!("the block the help shows must compile:\n{fixed}\n{errors:#?}");
    }
}
