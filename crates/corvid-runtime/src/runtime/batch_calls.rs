//! `with batch` (batch requests BR-3): a prompt call sent to the provider's
//! batch API from a durable job.
//!
//! Each run of the job takes one step, recorded under the call's journal
//! label before the next is taken:
//!
//! 1. The intent, with the call's custom id, is recorded before anything is
//!    sent; the request is submitted under that id; the provider's batch id
//!    is recorded; the job waits.
//! 2. A run that finds an intent without a batch id stopped after
//!    submitting, or before: it finds the batch by its custom id, and
//!    submits only when the provider has none. A batch is never paid for
//!    twice. An intent the provider certainly refused (a rate limit, a bad
//!    request) submitted nothing, and the next run submits again.
//! 3. A run with a batch id checks it: still running, the job waits again;
//!    answered, the answer is returned, and the caller journals it as any
//!    model call; failed, the prompt fails with the provider's reason.
//!
//! The job waits by ending its run with [`RuntimeError::JobWaiting`], which
//! releases its worker (BR-2). Checks come after 1, 2 and 4 minutes, then
//! every 10: when to look again, which costs nothing, not a policy.

use std::sync::Arc;

use serde_json::json;

use super::Runtime;
use crate::errors::RuntimeError;
use crate::llm::batch::BatchState;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse};
use crate::tracing::now_ms;

/// How long to wait before the next check, after `checks` checks.
fn next_check_after_ms(checks: u64) -> u64 {
    match checks {
        0 => 60_000,
        1 => 120_000,
        2 => 240_000,
        _ => 600_000,
    }
}

impl Runtime {
    /// The adapter a `with batch` call is sent through, after the refusals
    /// that come before anything is sent: outside a durable job, and to a
    /// provider with no batch API. Never sent as an ordinary call instead.
    pub(super) fn batch_adapter(&self, req: &LlmRequestRef<'_>) -> Result<Arc<dyn LlmAdapter>, RuntimeError> {
        if self.durable_job().is_none() {
            return Err(RuntimeError::BatchOutsideDurableJob { prompt: req.prompt.to_string() });
        }
        let adapter = self.llms.adapter_for_model(req.model)?;
        if adapter.batch().is_none() {
            return Err(RuntimeError::BatchUnsupported {
                prompt: req.prompt.to_string(),
                model: req.model.to_string(),
                provider: adapter.serving_adapter_name().to_string(),
            });
        }
        // A function-calling prompt's turn needs a provider that answers
        // with function calls (batch requests BR-6).
        if req.tool_turn.is_some() && !adapter.supports_tool_turns() {
            return Err(RuntimeError::Other(format!(
                "the prompt `{}` calls functions `with batch`, and `{}` cannot answer with function calls yet; send it to a model whose provider can (OpenAI), or call it without `with batch`",
                req.prompt,
                adapter.serving_adapter_name()
            )));
        }
        Ok(adapter)
    }

    /// Take this run's step for the batch call journaled under `label`: its
    /// answer, or [`RuntimeError::JobWaiting`] until the next check.
    pub(super) async fn batch_answer(&self, req: &LlmRequestRef<'_>, label: &str, adapter: &dyn LlmAdapter) -> Result<LlmResponse, RuntimeError> {
        let job = self.durable_job().ok_or_else(|| RuntimeError::BatchOutsideDurableJob { prompt: req.prompt.to_string() })?;
        let api = adapter.batch().ok_or_else(|| RuntimeError::BatchUnsupported {
            prompt: req.prompt.to_string(),
            model: req.model.to_string(),
            provider: adapter.serving_adapter_name().to_string(),
        })?;
        let step_label = format!("{label}/batch");
        // The provider's custom id: the job and the call, within the 64
        // letters, digits, `-` and `_` every batch API accepts.
        let custom_id = format!("corvid-{}", &corvid_models::sha256_hex(format!("{}:{label}", job.job_id).as_bytes())[..40]);
        let step = job.recorded(&step_label)?;
        let waiting = |until_ms: u64, batch_id: &str, progress: String| RuntimeError::JobWaiting {
            until_ms,
            reason: format!("the provider's batch `{batch_id}` for the prompt `{}` is running{progress}", req.prompt),
        };

        let Some(batch_id) = step.as_ref().and_then(|step| step["batch_id"].as_str()).map(str::to_owned) else {
            // An intent the provider certainly refused submitted nothing; any
            // other intent may have been submitted, so its batch is found
            // first.
            let found = match step {
                Some(step) if step["refused"] != json!(true) => api.find(&custom_id).await?,
                _ => {
                    job.record(&step_label, &json!({ "custom_id": custom_id, "checks": 0 }))?;
                    None
                }
            };
            let batch_id = match found {
                Some(batch_id) => batch_id,
                None => match api.submit(req, &custom_id).await {
                    Ok(batch_id) => batch_id,
                    Err(error @ RuntimeError::BatchNotSubmitted { .. }) => {
                        job.record(&step_label, &json!({ "custom_id": custom_id, "checks": 0, "refused": true }))?;
                        return Err(error);
                    }
                    Err(error) => return Err(error),
                },
            };
            job.record(&step_label, &json!({ "custom_id": custom_id, "batch_id": batch_id, "checks": 0 }))?;
            self.emit_host_event(
                "llm.batch_submitted",
                json!({ "prompt": req.prompt, "model": req.model, "batch_id": batch_id, "custom_id": custom_id }),
            );
            return Err(waiting(now_ms() + next_check_after_ms(0), &batch_id, String::new()));
        };

        let checks = step.as_ref().and_then(|step| step["checks"].as_u64()).unwrap_or(0) + 1;
        match api.check(req, &batch_id, &custom_id).await? {
            BatchState::Answered(response) => {
                self.emit_host_event("llm.batch_answered", json!({ "prompt": req.prompt, "model": req.model, "batch_id": batch_id, "checks": checks }));
                Ok(response)
            }
            BatchState::Failed(reason) => Err(RuntimeError::BatchFailed { prompt: req.prompt.to_string(), batch_id, reason }),
            BatchState::Running { finished, total } => {
                job.record(
                    &step_label,
                    &json!({ "custom_id": custom_id, "batch_id": batch_id, "checks": checks, "finished": finished, "total": total }),
                )?;
                self.emit_host_event(
                    "llm.batch_waiting",
                    json!({ "prompt": req.prompt, "model": req.model, "batch_id": batch_id, "checks": checks, "finished": finished, "total": total }),
                );
                let progress = match (finished, total) {
                    (Some(finished), Some(total)) => format!(", {finished} of {total} answered"),
                    _ => String::new(),
                };
                Err(waiting(now_ms() + next_check_after_ms(checks), &batch_id, progress))
            }
        }
    }
}
