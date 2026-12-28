//! Streamed connector calls (B05 slice 5).
//!
//! An operation that returns `Stream<T>` opens its response once and
//! yields one JSON event at a time as it arrives, framed by its declared
//! `streams:` format. The declared timeout bounds opening the response
//! and then the wait for each event, not the whole stream.
//!
//! Recording follows streamed prompts: the `ToolCall` is recorded when
//! the stream opens, and one `ToolResult` holding every event delivered
//! when it ends: `{"events": [...], "end": "complete" | "error" |
//! "cancelled", "error"?}`. A stream the program drops is recorded by the
//! guard's `Drop` as `cancelled`, with the events delivered so far.
//! Dropping the stream also drops the HTTP response, which closes the
//! upstream connection. Replay yields the recorded events, then the
//! recorded error if there was one, and never opens a connection.
//!
//! In a durable job the call is journaled as a tool call is
//! (`job_journal`): a stream that ends complete is recorded whole, under
//! the name a tool call with these arguments has, and a job that runs
//! again is given the recorded events without a request. A stream that
//! failed, or that the program stopped reading, records nothing, so the
//! next run opens it again.

use futures::StreamExt;
use std::pin::Pin;

use crate::connectors::build_connector_request;
use crate::errors::RuntimeError;
use crate::http_events::{EventFramer, FramedEvent};
use crate::tracing::{now_ms, Tracer};
use corvid_trace_schema::TraceEvent;

use super::job_journal::Journaled;
use super::Runtime;

/// The events of a streamed connector call, each a JSON value.
pub type ConnectorEventStream =
    Pin<Box<dyn futures::Stream<Item = Result<serde_json::Value, RuntimeError>> + Send>>;

impl Runtime {
    /// Open the streamed connector operation `name`. See the module docs.
    /// `args` is what every record of the call holds; `implementation`
    /// is what the request is built from (they differ only for a file
    /// body, recorded by digest).
    pub async fn call_connector_stream(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
        implementation: Vec<serde_json::Value>,
    ) -> Result<ConnectorEventStream, RuntimeError> {
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                args: args.clone(),
            });
        }
        if let Some(replay) = self.replay_source()? {
            let recorded = replay.replay_tool_stream(name, &args)?;
            return Ok(replayed_stream(name, recorded));
        }
        let spec = self
            .connector_calls
            .get(name)
            .ok_or_else(|| RuntimeError::UnknownTool(name.to_string()))?;
        let mut recording = StreamRecording::new(self.tracer.clone(), name);
        let in_job = self.durable_job().map(|job| job.lookup("tool", &serde_json::json!({ "tool": name, "args": args }))).transpose()?;
        match in_job {
            Some(Journaled::Served(recorded)) => {
                recording.served(recorded.clone());
                return Ok(replayed_stream(name, recorded));
            }
            Some(Journaled::Record(label)) => recording.journal = Some((self.clone(), label)),
            Some(Journaled::Off) | None => {}
        }
        let opened = async {
            let resolve = |secret: &str| self.secrets.read_env(secret).ok().and_then(|read| read.value);
            let request = build_connector_request(spec, &implementation, &resolve).map_err(|e| e.into_runtime_error())?;
            self.http_policy.check(&request.url)?;
            if let Some((limit, window_secs)) = spec.rate_limit {
                self.check_connector_rate_limit(&spec.connector, limit, window_secs)?;
            }
            let record = |observation| self.record_http_exchange(Some(&spec.connector), &spec.operation, observation);
            let opened = self.http.open_stream(&request, &record).await?;
            if !(200..300).contains(&opened.status) {
                return Err(RuntimeError::ToolFailed {
                    tool: spec.operation.clone(),
                    message: format!("provider returned HTTP {}", opened.status),
                });
            }
            Ok(opened)
        }
        .await;
        // `on failure` over `Stream<Result<T, E>>` (decision 7): each event
        // is recorded and yielded as `Ok`, and an outage as one final `Err`
        // event, after which the stream ends complete. Governance failures
        // (replay divergence above, budgets in the caller) never reach this
        // and stay loud.
        let on_failure = spec.on_failure.clone();
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                if let Some((variant, takes_reason)) = &on_failure {
                    let item = crate::connectors::failure_result(variant, *takes_reason, &failure_reason(&error));
                    recording.events.push(item.clone());
                    recording.complete()?;
                    return Ok(Box::pin(futures::stream::once(async move { Ok(item) })));
                }
                recording.finish("error", Some(error.to_string()));
                return Err(error);
            }
        };
        let format = spec.streams.ok_or_else(|| RuntimeError::ToolFailed {
            tool: spec.operation.clone(),
            message: "the operation declares no `streams:` format".to_string(),
        })?;
        let framer = EventFramer::new(format, spec.stream_until.clone());
        let operation = spec.operation.clone();
        let timeout = opened.timeout;
        let stream = async_stream::stream! {
            let mut recording = recording;
            let mut framer = framer;
            let mut body = opened.response.bytes_stream();
            let mut ready: std::collections::VecDeque<FramedEvent> = Default::default();
            let mut ended = false;
            loop {
                if let Some(event) = ready.pop_front() {
                    match event {
                        FramedEvent::End => {
                            if let Err(error) = recording.complete() {
                                yield Err(error);
                            }
                            break;
                        }
                        FramedEvent::Data(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                            Ok(value) => {
                                let value = match &on_failure {
                                    Some(_) => serde_json::json!({ "tag": "ok", "ok": value }),
                                    None => value,
                                };
                                recording.events.push(value.clone());
                                yield Ok(value);
                            }
                            Err(err) => {
                                let error = stream_error(&operation, format!("an event that is not JSON ({err}): {text}"));
                                if let Some((variant, takes_reason)) = &on_failure {
                                    let item = crate::connectors::failure_result(variant, *takes_reason, &failure_reason(&error));
                                    recording.events.push(item.clone());
                                    yield recording.complete().map(|()| item);
                                    break;
                                }
                                recording.finish("error", Some(error.to_string()));
                                yield Err(error);
                                break;
                            }
                        },
                    }
                    continue;
                }
                if ended {
                    if let Err(error) = recording.complete() {
                        yield Err(error);
                    }
                    break;
                }
                let framed = match tokio::time::timeout(timeout, body.next()).await {
                    Err(_) => Err(format!("no event within its declared timeout of {}s", timeout.as_secs())),
                    Ok(None) => {
                        ended = true;
                        framer.finish()
                    }
                    Ok(Some(Err(err))) => Err(format!("the stream broke: {err}")),
                    Ok(Some(Ok(bytes))) => framer.feed(&bytes),
                };
                match framed {
                    Ok(events) => ready.extend(events),
                    Err(message) => {
                        let error = stream_error(&operation, message);
                        if let Some((variant, takes_reason)) = &on_failure {
                            let item = crate::connectors::failure_result(variant, *takes_reason, &failure_reason(&error));
                            recording.events.push(item.clone());
                            yield recording.complete().map(|()| item);
                            break;
                        }
                        recording.finish("error", Some(error.to_string()));
                        yield Err(error);
                        break;
                    }
                }
            }
        };
        Ok(Box::pin(stream))
    }
}

/// The reason an `on failure` variant carries: the failure's message, as
/// a request's `on failure` reason is.
fn failure_reason(error: &RuntimeError) -> String {
    match error {
        RuntimeError::ToolFailed { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

fn stream_error(operation: &str, message: String) -> RuntimeError {
    RuntimeError::ToolFailed { tool: operation.to_string(), message }
}

/// A recorded stream, replayed: its events, then its error if it had one.
fn replayed_stream(name: &str, recorded: serde_json::Value) -> ConnectorEventStream {
    let events: Vec<serde_json::Value> = recorded
        .get("events")
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default();
    let error = (recorded.get("end").and_then(|e| e.as_str()) == Some("error")).then(|| RuntimeError::ToolFailed {
        tool: name.to_string(),
        message: recorded.get("error").and_then(|e| e.as_str()).unwrap_or("the recorded stream failed").to_string(),
    });
    let items = events.into_iter().map(Ok).chain(error.map(Err));
    Box::pin(futures::stream::iter(items.collect::<Vec<_>>()))
}

/// Records the stream's `ToolResult` exactly once: when it ends, fails,
/// or is dropped before either (`cancelled`).
struct StreamRecording {
    tracer: Tracer,
    tool: String,
    events: Vec<serde_json::Value>,
    finished: bool,
    /// In a durable job: the runtime bound to it and the label to record
    /// the stream under when it ends complete.
    journal: Option<(Runtime, String)>,
}

impl StreamRecording {
    fn new(tracer: Tracer, tool: &str) -> Self {
        Self { tracer, tool: tool.to_string(), events: Vec::new(), finished: false, journal: None }
    }

    /// The stream ended complete: record it in the job's journal, when it
    /// runs in a job, then in the trace. A journal that cannot be written
    /// is the stream's failure, as it is a tool call's.
    fn complete(&mut self) -> Result<(), RuntimeError> {
        let journaled = match self.journal.take() {
            Some((runtime, label)) if !self.finished => runtime.journal_record(&label, &serde_json::json!({ "events": self.events, "end": "complete" })),
            _ => Ok(()),
        };
        self.finish("complete", None);
        journaled
    }

    /// The stream was served from the job's journal: its recorded result
    /// is the trace's, and nothing more is recorded for it.
    fn served(&mut self, recorded: serde_json::Value) {
        self.finished = true;
        self.emit(recorded);
    }

    fn finish(&mut self, end: &str, error: Option<String>) {
        if self.finished {
            return;
        }
        self.finished = true;
        let mut result = serde_json::json!({ "events": std::mem::take(&mut self.events), "end": end });
        if let Some(error) = error {
            result["error"] = serde_json::json!(error);
        }
        self.emit(result);
    }

    fn emit(&self, result: serde_json::Value) {
        if !self.tracer.is_enabled() {
            return;
        }
        self.tracer.emit(TraceEvent::ToolResult {
            ts_ms: now_ms(),
            run_id: self.tracer.run_id().to_string(),
            tool: self.tool.clone(),
            result,
        });
    }
}

impl Drop for StreamRecording {
    fn drop(&mut self) {
        self.finish("cancelled", None);
    }
}
