//! The hash of a function's source text: what a durable job names a
//! prompt's functions by, on both engines.
//!
//! A function-calling prompt in a durable job keeps its own journal, named
//! partly by the functions the model may call. Both engines read that name
//! from the hash lowering stores on each declaration and lambda, so a job
//! started on the interpreter resumes in a built program, and the other way
//! round. See `docs/proposals/function-calling-prompts-in-native-code.md`,
//! "Decided for slice 3".

use corvid_ast::Span;

/// SHA-256 of `text`, with every `\r\n` read as `\n`, as lowercase hex.
///
/// A file checked out with Windows line endings names its jobs as it does
/// on any other system. This is the one function that hashes source for a
/// journal's name; nothing else may.
pub fn source_hash(text: &str) -> String {
    corvid_models::sha256_hex(text.replace("\r\n", "\n").as_bytes())
}

/// The hash of the text `span` covers in `source`, when lowering was given
/// the source and the span lies inside it.
pub(crate) fn source_hash_of(source: Option<&str>, span: Span) -> Option<String> {
    source.and_then(|text| text.get(span.start..span.end)).map(source_hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_line_ending_does_not_change_the_hash() {
        assert_eq!(source_hash("fn f() -> Int:\r\n    return 1\r\n"), source_hash("fn f() -> Int:\n    return 1\n"));
    }

    #[test]
    fn different_text_has_a_different_hash() {
        assert_ne!(source_hash("fn f() -> Int:\n    return 1\n"), source_hash("fn f() -> Int:\n    return 2\n"));
    }

    #[test]
    fn a_span_outside_the_source_has_no_hash() {
        let span = Span { start: 2, end: 99, expansion: None };
        assert_eq!(source_hash_of(Some("short"), span), None);
        assert_eq!(source_hash_of(None, Span { start: 0, end: 1, expansion: None }), None);
    }
}
