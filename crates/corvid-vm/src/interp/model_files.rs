//! The model files a program imports, on the interpreter (B51): finding
//! the file the driver opened for an import, and running a tokenizer's
//! `encode`, `decode` and `count` through the runtime, which traces each
//! one and serves it on replay.

use super::{ExprFlow, Interpreter};
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::Span;
use corvid_models::{LoadedModel, TokenizerOperation};
use corvid_runtime::{TokenizerInput, TokenizerOutput};
use std::sync::Arc;

impl<'ir> Interpreter<'ir> {
    /// The file opened for the model import named `name`.
    pub(super) fn opened_model(&self, name: &str, span: Span) -> Result<LoadedModel, InterpError> {
        self.ir
            .imports
            .iter()
            .find_map(|import| match (&import.source, &import.alias) {
                (corvid_ir::IrImportSource::Model, Some(alias)) if alias == name => import.model.clone(),
                _ => None,
            })
            .ok_or_else(|| {
                InterpError::new(
                    InterpErrorKind::DispatchFailed(format!("the model `{name}` was not opened for this run")),
                    span,
                )
            })
    }

    /// `tok.encode(text)`, `tok.decode(ids)` or `tok.count(text)`.
    pub(super) async fn call_tokenizer(
        &self,
        name: &str,
        operation: TokenizerOperation,
        args: &[Value],
        span: Span,
    ) -> Result<ExprFlow, InterpError> {
        let dispatch = |message: String| InterpError::new(InterpErrorKind::DispatchFailed(message), span);
        let LoadedModel::Tokenizer(file) = self.opened_model(name, span)? else {
            return Err(dispatch(format!("`{name}` is a model, not a tokenizer")));
        };
        let input = match (operation, args) {
            (TokenizerOperation::Encode | TokenizerOperation::Count, [Value::String(text)]) => {
                TokenizerInput::Text(text.to_string())
            }
            (TokenizerOperation::Decode, [Value::Tensor(ids)]) => TokenizerInput::Ids((**ids).clone()),
            _ => return Err(dispatch(format!("`{name}.{}` was given the wrong arguments", operation.name()))),
        };
        let output = self
            .runtime
            .call_tokenizer(name, file, operation, input)
            .await
            .map_err(|error| InterpError::new(InterpErrorKind::Runtime(error), span))?;
        Ok(ExprFlow::Value(match output {
            TokenizerOutput::Ids(ids) => Value::Tensor(Arc::new(ids)),
            TokenizerOutput::Text(text) => Value::String(Arc::from(text)),
            TokenizerOutput::Count(count) => Value::Int(count),
        }))
    }
}
