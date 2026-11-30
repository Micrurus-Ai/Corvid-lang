//! The model files a program imports, on the interpreter (Native model
//! inference): finding the file the driver opened for an import, running a
//! tokenizer's `encode`, `decode` and `count`, and a speech model's
//! `transcribe`, through the runtime, which traces each one and serves it
//! on replay.

use super::{ExprFlow, Interpreter};
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::Span;
use corvid_models::{LoadedModel, TokenizerOperation};
use corvid_runtime::{AudioInput, TokenizerInput, TokenizerOutput, TranscriptSegment};
use std::sync::Arc;

impl<'ir> Interpreter<'ir> {
    /// The file opened for the model import named `name` in the module
    /// `declared_in` (`None` for the program's own file).
    pub(super) fn opened_model(&self, name: &str, declared_in: Option<&std::path::Path>, span: Span) -> Result<LoadedModel, InterpError> {
        self.ir
            .imports
            .iter()
            .find_map(|import| match (&import.source, &import.alias) {
                (corvid_ir::IrImportSource::Model, Some(alias)) if alias == name && import.declared_in.as_deref() == declared_in => {
                    import.model.clone()
                }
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
        declared_in: Option<&std::path::Path>,
        args: &[Value],
        span: Span,
    ) -> Result<ExprFlow, InterpError> {
        let dispatch = |message: String| InterpError::new(InterpErrorKind::DispatchFailed(message), span);
        let LoadedModel::Tokenizer(file) = self.opened_model(name, declared_in, span)? else {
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

    /// `listen.transcribe(audio)`: a stream of `Segment`s, each yielded as
    /// its window is decoded. The audio is an `Upload` or `Bytes`.
    pub(super) async fn call_transcribe(&self, name: &str, declared_in: Option<&std::path::Path>, args: &[Value], span: Span) -> Result<ExprFlow, InterpError> {
        let LoadedModel::Speech(file) = self.opened_model(name, declared_in, span)? else {
            return Err(InterpError::new(InterpErrorKind::DispatchFailed(format!("`{name}` is not a speech model")), span));
        };
        let audio = recording(name, args, span)?;
        let segments = self.runtime.transcribe(name, file, audio).await.map_err(|error| InterpError::new(InterpErrorKind::Runtime(error), span))?;
        Ok(ExprFlow::Value(Value::Stream(segment_stream(segments, span))))
    }

    /// `scribe.transcribe(audio)` on a declared model that `transcribes:
    /// true` (AI breadth B1): the provider transcribes the recording, and
    /// its segments stream as a local model's do.
    pub(super) async fn call_transcribe_hosted(&self, model: &str, args: &[Value], span: Span) -> Result<ExprFlow, InterpError> {
        let audio = recording(model, args, span)?;
        let segments = self.runtime.transcribe_hosted(model, audio).await.map_err(|error| InterpError::new(InterpErrorKind::Runtime(error), span))?;
        Ok(ExprFlow::Value(Value::Stream(segment_stream(segments, span))))
    }
}

/// The recording a `transcribe` call is given, an `Upload` or `Bytes`, with
/// its SHA-256, which the trace records in its place.
fn recording(name: &str, args: &[Value], span: Span) -> Result<AudioInput, InterpError> {
    let dispatch = |message: String| InterpError::new(InterpErrorKind::DispatchFailed(message), span);
    match args {
        [Value::Bytes(bytes)] => Ok(AudioInput { sha256: corvid_crypto::sha256(bytes).to_hex(), bytes: Arc::from(bytes.as_slice()) }),
        [Value::Struct(upload)] => {
            let bytes = crate::upload::upload_content(upload).map_err(dispatch)?;
            Ok(AudioInput { sha256: crate::upload::upload_sha256_hex(upload), bytes: Arc::from(bytes.as_slice()) })
        }
        _ => Err(dispatch(format!("`{name}.transcribe` takes the recording, an `Upload<Audio>` or `Bytes`"))),
    }
}

/// A transcript's segments as a Corvid `Stream<Segment>`, each handed on
/// as it arrives; a failure ends the stream.
fn segment_stream(mut segments: corvid_runtime::TranscriptStream, span: Span) -> crate::value::StreamValue {
    let (sender, stream) = crate::value::StreamValue::channel(super::effect_compose::default_stream_backpressure());
    stream.spawn_producer(async move {
        while let Some(item) = futures::StreamExt::next(&mut segments).await {
            let next = item
                .map_err(|error| InterpError::new(InterpErrorKind::Runtime(error), span))
                .and_then(|segment| segment_value(&segment).map_err(|message| InterpError::new(InterpErrorKind::DispatchFailed(message), span)));
            let stop = next.is_err();
            if !sender.send(next).await || stop {
                break;
            }
        }
    });
    stream
}

/// What a model call returns, as the checker types it
/// (`corvid_types::checker`'s `model_result_type`): its one output, or a
/// `name.Outputs` record with a field per output, in the file's order.
pub(super) fn model_result(name: &str, names: Vec<String>, outputs: Vec<corvid_models::TensorValue>) -> Result<Value, String> {
    if names.len() != outputs.len() {
        return Err(format!("the model `{name}` declares {} outputs but returned {}", names.len(), outputs.len()));
    }
    let mut outputs = outputs.into_iter().map(|output| Value::Tensor(Arc::new(output)));
    if names.len() == 1 {
        return outputs.next().ok_or_else(|| format!("the model `{name}` returned no output"));
    }
    let record = format!("{name}.{}", corvid_types::ModelOutputs::NAME);
    Ok(Value::Struct(crate::value::StructValue::new(corvid_types::MODEL_OUTPUTS_TYPE_ID, record, names.into_iter().zip(outputs))))
}

/// A transcript segment as the compiler-known `Segment` record, its fields
/// in the order `corvid_types::segment_fields` lists them.
fn segment_value(segment: &TranscriptSegment) -> Result<Value, String> {
    let at = |ms: u64| {
        i64::try_from(ms)
            .ok()
            .and_then(|ms| corvid_time::Duration::of(ms, corvid_time::TimeUnit::Milliseconds).ok())
            .map(Value::Duration)
            .ok_or_else(|| format!("a segment's time {ms} ms is out of range"))
    };
    let values = [at(segment.start_ms)?, at(segment.end_ms)?, Value::String(Arc::from(segment.text.as_str()))];
    let fields = corvid_types::segment_fields().into_iter().map(|(name, _)| name.to_string()).zip(values);
    Ok(Value::Struct(crate::value::StructValue::new(corvid_types::SEGMENT_TYPE_ID, "Segment", fields)))
}
