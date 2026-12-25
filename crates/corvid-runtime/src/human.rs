//! Human input primitives for `ask` and `choose`.
//!
//! These are separate from approvals: approval decides whether an effect may
//! proceed, while human input supplies typed data or selects among values.

use crate::errors::RuntimeError;
use futures::future::BoxFuture;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex};

pub trait HumanInteractor: Send + Sync {
    fn ask<'a>(&'a self, req: &'a HumanInputRequest) -> BoxFuture<'a, Result<Value, RuntimeError>>;

    fn choose<'a>(
        &'a self,
        req: &'a HumanChoiceRequest,
    ) -> BoxFuture<'a, Result<usize, RuntimeError>>;
}

#[derive(Debug, Clone)]
pub struct HumanInputRequest {
    pub prompt: String,
    pub expected_type: String,
}

#[derive(Debug, Clone)]
pub struct HumanChoiceRequest {
    pub options: Vec<Value>,
}

pub struct StdinHumanInteractor;

impl StdinHumanInteractor {
    pub fn new() -> Self {
        Self
    }
}

impl Default for StdinHumanInteractor {
    fn default() -> Self {
        Self::new()
    }
}

impl HumanInteractor for StdinHumanInteractor {
    fn ask<'a>(&'a self, req: &'a HumanInputRequest) -> BoxFuture<'a, Result<Value, RuntimeError>> {
        Box::pin(async move {
            let req = req.clone();
            tokio::task::spawn_blocking(move || {
                let stdout = std::io::stdout();
                let mut handle = stdout.lock();
                writeln!(handle, "corvid ask [{}]", req.expected_type)
                    .map_err(|err| RuntimeError::Other(err.to_string()))?;
                write!(handle, "{}: ", req.prompt)
                    .map_err(|err| RuntimeError::Other(err.to_string()))?;
                handle.flush().ok();

                let mut line = String::new();
                std::io::stdin()
                    .read_line(&mut line)
                    .map_err(|err| RuntimeError::Other(err.to_string()))?;
                parse_human_value(line.trim(), &req.expected_type)
            })
            .await
            .map_err(|err| RuntimeError::Other(format!("human input task failed: {err}")))?
        })
    }

    fn choose<'a>(
        &'a self,
        req: &'a HumanChoiceRequest,
    ) -> BoxFuture<'a, Result<usize, RuntimeError>> {
        Box::pin(async move {
            let req = req.clone();
            tokio::task::spawn_blocking(move || {
                if req.options.is_empty() {
                    return Err(RuntimeError::Other(
                        "choose requires at least one option".into(),
                    ));
                }
                let stdout = std::io::stdout();
                let mut handle = stdout.lock();
                writeln!(handle, "corvid choose")
                    .map_err(|err| RuntimeError::Other(err.to_string()))?;
                for (index, option) in req.options.iter().enumerate() {
                    writeln!(handle, "  {index}: {option}")
                        .map_err(|err| RuntimeError::Other(err.to_string()))?;
                }
                write!(handle, "select option index: ")
                    .map_err(|err| RuntimeError::Other(err.to_string()))?;
                handle.flush().ok();

                let mut line = String::new();
                std::io::stdin()
                    .read_line(&mut line)
                    .map_err(|err| RuntimeError::Other(err.to_string()))?;
                let index = line
                    .trim()
                    .parse::<usize>()
                    .map_err(|err| RuntimeError::Other(format!("invalid choice index: {err}")))?;
                if index >= req.options.len() {
                    return Err(RuntimeError::Other(format!(
                        "choice index {index} out of range for {} options",
                        req.options.len()
                    )));
                }
                Ok(index)
            })
            .await
            .map_err(|err| RuntimeError::Other(format!("human choice task failed: {err}")))?
        })
    }
}

/// Where a run has no person to ask. Who would answer an `ask` or a
/// `choose` is not there, so each is refused with
/// [`RuntimeError::NoPersonToAsk`], naming why and what to do, and nothing
/// reads a terminal nobody is at
/// (`docs/proposals/a-job-runs-with-its-projects-settings.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoOneToAsk {
    /// A durable job, run by `corvid jobs run` or `corvid schedule run`:
    /// no one waits on it, and the worker's terminal belongs to whoever
    /// started the worker.
    Job,
    /// A request `corvid serve` answers, or a durable run it started: the
    /// caller is at a page or a client, not at the server's terminal.
    ServedRequest,
}

impl NoOneToAsk {
    /// Why no one can answer here, and what to do instead.
    pub fn reason(self) -> &'static str {
        match self {
            NoOneToAsk::Job => "a job has no person waiting on it. Ask in an action a person calls, or give the job the answer as its input when it is enqueued",
            NoOneToAsk::ServedRequest => "a served request's caller is not at the server's terminal. Take the answer as the action's input, so the page or client asks for it",
        }
    }

    fn refused(self, call: String) -> RuntimeError {
        RuntimeError::NoPersonToAsk { call, reason: self.reason().to_string() }
    }
}

impl HumanInteractor for NoOneToAsk {
    fn ask<'a>(&'a self, req: &'a HumanInputRequest) -> BoxFuture<'a, Result<Value, RuntimeError>> {
        Box::pin(async move { Err(self.refused(format!("ask(\"{}\", {})", req.prompt, req.expected_type))) })
    }

    fn choose<'a>(
        &'a self,
        req: &'a HumanChoiceRequest,
    ) -> BoxFuture<'a, Result<usize, RuntimeError>> {
        Box::pin(async move { Err(self.refused(format!("choose(one of {})", req.options.len()))) })
    }
}

pub struct ProgrammaticHumanInteractor {
    answers: Mutex<VecDeque<Value>>,
    choices: Mutex<VecDeque<usize>>,
}

impl ProgrammaticHumanInteractor {
    pub fn new(
        answers: impl IntoIterator<Item = Value>,
        choices: impl IntoIterator<Item = usize>,
    ) -> Self {
        Self {
            answers: Mutex::new(answers.into_iter().collect()),
            choices: Mutex::new(choices.into_iter().collect()),
        }
    }
}

impl HumanInteractor for ProgrammaticHumanInteractor {
    fn ask<'a>(
        &'a self,
        _req: &'a HumanInputRequest,
    ) -> BoxFuture<'a, Result<Value, RuntimeError>> {
        Box::pin(async move {
            self.answers
                .lock()
                .expect("human answers lock poisoned")
                .pop_front()
                .ok_or_else(|| RuntimeError::Other("no programmatic human answer available".into()))
        })
    }

    fn choose<'a>(
        &'a self,
        req: &'a HumanChoiceRequest,
    ) -> BoxFuture<'a, Result<usize, RuntimeError>> {
        Box::pin(async move {
            let index = self
                .choices
                .lock()
                .expect("human choices lock poisoned")
                .pop_front()
                .ok_or_else(|| {
                    RuntimeError::Other("no programmatic human choice available".into())
                })?;
            if index >= req.options.len() {
                return Err(RuntimeError::Other(format!(
                    "choice index {index} out of range for {} options",
                    req.options.len()
                )));
            }
            Ok(index)
        })
    }
}

impl From<ProgrammaticHumanInteractor> for Arc<dyn HumanInteractor> {
    fn from(value: ProgrammaticHumanInteractor) -> Self {
        Arc::new(value)
    }
}

fn parse_human_value(raw: &str, expected_type: &str) -> Result<Value, RuntimeError> {
    match expected_type {
        "Int" => raw
            .parse::<i64>()
            .map(Value::from)
            .map_err(|err| RuntimeError::Other(format!("invalid Int input: {err}"))),
        // Read as `parse_float` reads text, so a person's answer never
        // becomes NaN or an infinity.
        "Float" => crate::string::parse_float(raw)
            .map(Value::from)
            .map_err(|err| RuntimeError::Other(format!("invalid Float input: {err}"))),
        "Bool" => match raw.to_ascii_lowercase().as_str() {
            "true" | "yes" | "y" => Ok(Value::Bool(true)),
            "false" | "no" | "n" => Ok(Value::Bool(false)),
            _ => Err(RuntimeError::Other("invalid Bool input".into())),
        },
        "Nothing" => Ok(Value::Null),
        "String" => Ok(Value::String(raw.to_string())),
        _ => serde_json::from_str(raw).map_err(|err| {
            RuntimeError::Other(format!(
                "expected JSON for `{expected_type}` human input: {err}"
            ))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A person's answer for a `Float` is read as `parse_float` reads text:
    /// never as NaN or an infinity, and a leading `+` is a sign.
    #[test]
    fn a_float_answer_is_read_as_parse_float_reads_text() {
        assert_eq!(parse_human_value("2.5", "Float").ok(), Some(Value::from(2.5)));
        assert_eq!(parse_human_value("+5", "Float").ok(), Some(Value::from(5.0)));
        for typed in ["nan", "inf", "-Infinity", "1e400", "1e-500"] {
            let refused = parse_human_value(typed, "Float").expect_err(typed).to_string();
            assert!(refused.contains("invalid Float input: ") && refused.contains(&format!("`{typed}`")), "{typed}: {refused}");
        }
    }
}
