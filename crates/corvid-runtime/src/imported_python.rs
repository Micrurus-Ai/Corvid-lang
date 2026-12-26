//! What a declared return type makes of what an imported Python function
//! did. Both engines read it from the call's spec
//! ([`crate::python_calls::PythonCallSpec`]), so there is one rule for
//! "an exception is an `Err`". A runtime built without Python knows it
//! too: it replays such calls and refuses live ones.

use corvid_types::Type;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What a declared return type makes of what Python did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    /// The rule for a function declared to return `declared`. A grounded
    /// result is read in its plain shape, as the interpreter decodes it, so
    /// `Grounded<Result<T, String>>` and `Result<T, Grounded<String>>` hold
    /// an exception as their `Err` too.
    pub fn for_declared(declared: &Type) -> Self {
        match plain(declared) {
            Type::Result(_, error) if *plain(error) == Type::String => Self::ResultWithText,
            Type::Result(..) => Self::Result,
            _ => Self::Value,
        }
    }

    /// The `Result` a returned value stands for. A function may also answer
    /// as a `Result` itself, `{"err": ...}`, which is left as it is.
    pub fn answer(self, value: Value) -> Value {
        if self == Self::Value || corvid_public_json::is_result_form(&value) {
            return value;
        }
        json!({ "tag": "ok", "ok": value })
    }
}

/// `ty` without a `Grounded` around it.
fn plain(ty: &Type) -> &Type {
    match ty {
        Type::Grounded(inner) => plain(inner),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_result_with_text_errors_holds_an_exception() {
        let result = |error: Type| Type::Result(Box::new(Type::Int), Box::new(error));
        assert_eq!(PythonReturns::for_declared(&result(Type::String)), PythonReturns::ResultWithText);
        assert_eq!(PythonReturns::for_declared(&result(Type::Int)), PythonReturns::Result);
        assert_eq!(PythonReturns::for_declared(&Type::Float), PythonReturns::Value);
        assert_eq!(
            PythonReturns::for_declared(&Type::Grounded(Box::new(result(Type::String)))),
            PythonReturns::ResultWithText
        );
        assert_eq!(
            PythonReturns::for_declared(&result(Type::Grounded(Box::new(Type::String)))),
            PythonReturns::ResultWithText
        );
    }
}
