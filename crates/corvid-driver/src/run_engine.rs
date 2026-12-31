//! What `corvid run` says about the engine a program ran on.
//!
//! `corvid run` checks a program before it builds it
//! (`native_ability`) and runs on the interpreter what native code cannot
//! run yet. When that check passes a program and code generation then
//! cannot build it, the two parts of the compiler disagree. The program is
//! correct and nothing of it has run, so plain `corvid run` runs it on the
//! interpreter and says so in one line that asks for a report;
//! `--target native` refuses, in the same words. This file holds those
//! words, and the line `--show-engine` asks for.

use corvid_codegen_cl::{CodegenError, CodegenErrorKind};
use corvid_ir::{IrFile, IrImportSource};

/// Where a disagreement inside the compiler is reported.
pub const REPORT_AT: &str = "https://github.com/Micrurus-Ai/Corvid-lang/issues";

/// What `--show-engine` prints before a native binary starts.
pub(crate) const RAN_AS_NATIVE_CODE: &str = "↻ running as native code";

/// What `--show-engine` prints when the interpreter was asked for.
pub(crate) const INTERPRETER_ASKED_FOR: &str =
    "↻ running via interpreter: asked for with `--target interpreter` or `[run] target` in corvid.toml";

/// Code generation's own failure to compile the program, when `error` is
/// one: a construct it refuses, or a fault raised while compiling. Both
/// come before a binary exists. A failed link or a file that cannot be
/// written is this machine's, not the program's, and is not one.
pub(crate) fn late_refusal(error: &anyhow::Error) -> Option<&CodegenError> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<CodegenError>())
        .filter(|refusal| matches!(refusal.kind, CodegenErrorKind::NotSupported(_) | CodegenErrorKind::Cranelift(_) | CodegenErrorKind::Internal(_)))
}

/// The refusal in words, with its line when the place is known. A span
/// counts from the start of the file it is in, and code generation gives
/// no file, so a line is given only for a program of one Corvid file.
pub(crate) fn late_refusal_words(refusal: &CodegenError, ir: &IrFile, source: &str) -> String {
    let reason = match &refusal.kind {
        CodegenErrorKind::NotSupported(reason) => reason.clone(),
        other => other.to_string(),
    };
    let one_file = ir.imports.iter().all(|import| matches!(import.source, IrImportSource::Python));
    let span = refusal.span;
    if one_file && span.start < span.end && span.end <= source.len() {
        let line = source.as_bytes()[..span.start].iter().filter(|byte| **byte == b'\n').count() + 1;
        format!("{reason} (line {line})")
    } else {
        reason
    }
}

/// The sentence that asks for a report, shared by both lines below.
fn report_request() -> String {
    format!(
        "`corvid check --native` did not list this, which is a bug in Corvid and not in your program; please report it at {REPORT_AT}"
    )
}

/// What plain `corvid run` prints, once, before it runs the program on the
/// interpreter in place of a native build that failed.
pub(crate) fn fell_back_line(words: &str) -> String {
    format!("↻ running via interpreter: native code could not build this program: {words}. {}", report_request())
}

/// What `corvid run --target native` prints for the same failure. The
/// author asked for native code, so the run stops.
pub(crate) fn native_refused_line(words: &str) -> String {
    format!(
        "error: `--target=native` refused: {words}. Run without `--target` to fall back to the interpreter. {}",
        report_request()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use corvid_ast::Span;

    fn ir_of(source: &str) -> IrFile {
        crate::compile_to_ir(source).expect("compile")
    }

    const PROGRAM: &str = "agent main() -> Int:\n    return 1\n";

    #[test]
    fn a_refusal_and_a_fault_of_code_generation_are_found_through_what_wraps_them() {
        let refused: anyhow::Result<()> = Err(anyhow::Error::new(CodegenError::not_supported("this pattern requires the interpreter", Span::new(0, 0))));
        let refused = refused.context("native codegen failed for `shop`").context("failed to run `shop.cor`").unwrap_err();
        assert!(late_refusal(&refused).is_some(), "a refusal is found under two contexts");
        let fault = anyhow::Error::new(CodegenError::cranelift("verifier", Span::new(0, 0)));
        assert!(late_refusal(&fault).is_some(), "a fault while compiling is one too");
    }

    #[test]
    fn a_failed_link_or_write_and_any_other_error_are_not_late_refusals() {
        for error in [
            anyhow::Error::new(CodegenError::link("cc: not found")),
            anyhow::Error::new(CodegenError::io("disk full")),
            anyhow::Error::new(CodegenError::no_entry_agent("no agent to start with")),
            anyhow::anyhow!("native codegen does not yet support: said in words only"),
        ] {
            assert!(late_refusal(&error).is_none(), "{error:#}");
        }
    }

    #[test]
    fn the_words_give_the_line_in_a_program_of_one_file_and_none_without_a_place() {
        let ir = ir_of(PROGRAM);
        let at = PROGRAM.find("return").unwrap();
        let placed = CodegenError::not_supported("this pattern requires the interpreter", Span::new(at, at + 6));
        assert_eq!(late_refusal_words(&placed, &ir, PROGRAM), "this pattern requires the interpreter (line 2)");
        let nowhere = CodegenError::not_supported("this pattern requires the interpreter", Span::new(0, 0));
        assert_eq!(late_refusal_words(&nowhere, &ir, PROGRAM), "this pattern requires the interpreter");
        let past = CodegenError::not_supported("this pattern requires the interpreter", Span::new(900, 910));
        assert_eq!(late_refusal_words(&past, &ir, PROGRAM), "this pattern requires the interpreter");
    }

    #[test]
    fn both_lines_carry_the_refusal_and_ask_for_a_report_in_plain_words() {
        let fell_back = fell_back_line("this pattern requires the interpreter (line 5)");
        assert!(fell_back.starts_with("↻ running via interpreter: native code could not build this program: this pattern requires the interpreter (line 5). "), "{fell_back}");
        let refused = native_refused_line("this pattern requires the interpreter (line 5)");
        assert!(refused.starts_with("error: `--target=native` refused: this pattern requires the interpreter (line 5). Run without `--target` to fall back to the interpreter. "), "{refused}");
        for line in [fell_back, refused] {
            assert!(line.contains("a bug in Corvid and not in your program"), "{line}");
            assert!(line.ends_with(REPORT_AT), "{line}");
            assert!(!line.contains('\n'), "one line: {line}");
            assert!(!line.contains("codegen") && !line.contains("[0.."), "no compiler jargon: {line}");
        }
    }
}
