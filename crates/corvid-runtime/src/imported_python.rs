//! What a call to an imported Python function names. A runtime built
//! without Python knows it too: it replays such calls and refuses live ones.

use serde_json::{json, Value};

/// A typed function a program imports from Python.
#[derive(Clone, Copy)]
pub struct ImportedPython<'a> {
    /// The module as the source writes it, which is how traces name it.
    pub module: &'a str,
    pub member: &'a str,
    /// The project's own file, for a module written as a path.
    pub file: Option<&'a std::path::Path>,
    /// The effects the import declares.
    pub effects: &'a [String],
    pub returns: PythonReturns,
}

/// What a declared return type makes of what Python did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PythonReturns {
    /// The value itself. An exception stops the run.
    Value,
    /// A `Result`: a value is its `Ok`. An exception stops the run, because
    /// the declared error type cannot hold Python's words.
    Result,
    /// A `Result` whose error is a `String`: an exception is its `Err`.
    ResultWithText,
}

impl PythonReturns {
    /// The `Result` a returned value stands for. A function may also answer
    /// in the tagged form itself, `{"tag": "err", "err": ...}`.
    pub fn answer(self, value: Value) -> Value {
        let tagged = |tag: &str| value.as_object().is_some_and(|fields| fields.len() == 2 && fields.contains_key(tag) && fields.get("tag") == Some(&json!(tag)));
        if self == Self::Value || tagged("ok") || tagged("err") {
            return value;
        }
        json!({ "tag": "ok", "ok": value })
    }
}
