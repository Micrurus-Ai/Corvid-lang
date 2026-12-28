//! Anthropic Message Batches (batch requests BR-3c), for `with batch`
//! prompts.
//!
//! A call is submitted as a batch of one (`POST /v1/messages/batches`): its
//! messages request under the call's custom id. A check reads the batch
//! (`GET /v1/messages/batches/{id}`), and once it has ended, the call's
//! result (`GET /v1/messages/batches/{id}/results`), read exactly as an
//! ordinary message is.
//!
//! Anthropic's list of batches cannot be searched by custom id. A job whose
//! submission ended without a certain answer (a server error, a timeout, a
//! dropped connection) cannot find its batch, so it is refused by name
//! instead of submitting again: a batch is never paid for twice, at the cost
//! of asking a person in that rare case. A certain refusal (a rate limit, a
//! bad request) submitted nothing, and the next run submits again.

use futures::future::BoxFuture;
use serde_json::{json, Value};

use super::anthropic::{answer_from_message, build_request_body, AnthropicAdapter, ANTHROPIC_VERSION};
use super::batch::{BatchApi, BatchState};
use super::LlmRequestRef;
use crate::errors::RuntimeError;

fn failed(message: impl Into<String>) -> RuntimeError {
    RuntimeError::AdapterFailed { adapter: "anthropic".into(), message: message.into() }
}

impl AnthropicAdapter {
    fn batches_url(&self, path: &str) -> String {
        format!("{}/v1/messages/batches{path}", self.base_url.trim_end_matches('/'))
    }

    async fn read(&self, request: reqwest::RequestBuilder, what: &str) -> Result<String, RuntimeError> {
        let response = request
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .send()
            .await
            .map_err(|e| failed(format!("{what}: HTTP send failed: {}", crate::library_error::message(&e))))?;
        let status = response.status();
        let body = response.text().await.map_err(|e| failed(format!("{what}: reading the response failed: {}", crate::library_error::message(&e))))?;
        if !status.is_success() {
            return Err(failed(format!("{what}: HTTP {status}: {body}")));
        }
        Ok(body)
    }

    /// [`Self::read_json`] for the request that submits a batch: a client
    /// error there certainly submitted nothing (batch requests BR-3).
    async fn submit_json(&self, request: reqwest::RequestBuilder, what: &str) -> Result<Value, RuntimeError> {
        let request = request
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .build()
            .map_err(|e| failed(format!("{what}: building the request failed: {}", crate::library_error::message(&e))))?;
        let response = self.client.execute(request).await.map_err(|e| failed(format!("{what}: HTTP send failed: {}", crate::library_error::message(&e))))?;
        let status = response.status();
        let body = response.text().await.map_err(|e| failed(format!("{what}: reading the response failed: {}", crate::library_error::message(&e))))?;
        if super::batch::certainly_refused(status.as_u16()) {
            return Err(RuntimeError::BatchNotSubmitted { provider: "anthropic".into(), reason: format!("{what}: HTTP {status}: {body}") });
        }
        if !status.is_success() {
            return Err(failed(format!("{what}: HTTP {status}: {body}")));
        }
        serde_json::from_str(&body).map_err(|e| failed(format!("{what}: the response is not JSON: {e}")))
    }

    async fn read_json(&self, request: reqwest::RequestBuilder, what: &str) -> Result<Value, RuntimeError> {
        let body = self.read(request, what).await?;
        serde_json::from_str(&body).map_err(|e| failed(format!("{what}: the response is not JSON: {e}")))
    }
}

impl BatchApi for AnthropicAdapter {
    fn submit<'a>(&'a self, req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        Box::pin(async move {
            let body = json!({ "requests": [{ "custom_id": custom_id, "params": build_request_body(req)? }] });
            let batch = self.submit_json(self.client.post(self.batches_url("")).json(&body), "creating the message batch").await?;
            batch["id"].as_str().map(str::to_owned).ok_or_else(|| failed(format!("the created message batch has no id: {batch}")))
        })
    }

    fn find<'a>(&'a self, custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async move {
            Err(failed(format!(
                "the job stopped after starting to submit its batch request `{custom_id}` and before recording the batch's id, and Anthropic's batches cannot be found by their request's id; the batch may have been submitted. Check the Anthropic console's message batches for `{custom_id}`, then retry the job, or cancel it"
            )))
        })
    }

    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, batch_id: &'a str, custom_id: &'a str) -> BoxFuture<'a, Result<BatchState, RuntimeError>> {
        Box::pin(async move {
            let batch = self.read_json(self.client.get(self.batches_url(&format!("/{batch_id}"))), "reading the message batch").await?;
            let counts = &batch["request_counts"];
            match batch["processing_status"].as_str().unwrap_or_default() {
                "in_progress" | "canceling" => {
                    let finished: u64 = ["succeeded", "errored", "canceled", "expired"].iter().filter_map(|key| counts[*key].as_u64()).sum();
                    let total = counts["processing"].as_u64().map(|processing| processing + finished);
                    Ok(BatchState::Running { finished: Some(finished), total })
                }
                "ended" => {
                    let results = self.read(self.client.get(self.batches_url(&format!("/{batch_id}/results"))), "reading the message batch's results").await?;
                    for line in results.lines().filter(|line| !line.trim().is_empty()) {
                        let entry: Value = serde_json::from_str(line).map_err(|e| failed(format!("a batch result line is not JSON: {e}")))?;
                        if entry["custom_id"].as_str() != Some(custom_id) {
                            continue;
                        }
                        let result = &entry["result"];
                        return Ok(match result["type"].as_str().unwrap_or_default() {
                            "succeeded" => BatchState::Answered(answer_from_message(req, &result["message"])?),
                            "errored" => BatchState::Failed(
                                result["error"]["error"]["message"].as_str().map_or_else(|| result["error"].to_string(), str::to_owned),
                            ),
                            "canceled" => BatchState::Failed("the request was cancelled".into()),
                            "expired" => BatchState::Failed("the request expired before the provider answered it".into()),
                            other => return Err(failed(format!("a batch result has a type this runtime does not know, `{other}`"))),
                        });
                    }
                    Ok(BatchState::Failed("the batch ended with no result for this call".into()))
                }
                other => Err(failed(format!("the message batch `{batch_id}` has a status this runtime does not know, `{other}`"))),
            }
        })
    }
}
