//! How an arithmetic failure is named where a run records why it stopped:
//! the interpreter's words for one, which a row `show_each` could not draw
//! records on both engines.

/// What an arithmetic failure in `sentence`'s words (`division by zero`,
/// or a `Float` operation's sentence) is recorded as.
pub fn reason(sentence: &str) -> String {
    format!("arithmetic error: {sentence}")
}
