//! The OpenAI Batch API (batch requests BR-3b), for `with batch` prompts.
//!
//! A call is submitted as a batch of one: its chat completion request,
//! uploaded as a one-line JSONL file (`POST /v1/files`, purpose `batch`),
//! then a batch over that file (`POST /v1/batches`), carrying the call's
//! custom id in the request line and in the batch's metadata. The metadata
//! is how a job that stopped before recording its batch id finds the batch
//! again (`GET /v1/batches`) instead of submitting it twice. A check reads
//! the batch (`GET /v1/batches/{id}`), and once it has completed, the
//! answer from its output file (`GET /v1/files/{id}/content`), read exactly
//! as an ordinary completion is.

use futures::future::BoxFuture;
use serde_json::{json, Value};

use super::batch::{BatchApi, BatchState};
use super::openai::{build_request_body, completion_answer, OpenAiAdapter};
use super::LlmRequestRef;
use crate::errors::RuntimeError;

/// The batch metadata key that holds the call's custom id.
const CUSTOM_ID_KEY: &str = "corvid_custom_id";

fn failed(message: impl Into<String>) -> RuntimeError {
    RuntimeError::AdapterFailed { adapter: "openai".into(), message: message.into() }
}

impl OpenAiAdapter {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url.trim_end_matches('/'))
    }

    async fn read(&self, request: reqwest::RequestBuilder, what: &str) -> Result<String, RuntimeError> {
        let response = request.bearer_auth(&self.api_key).send().await.map_err(|e| failed(format!("{what}: HTTP send failed: {}", crate::library_error::message(&e))))?;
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
        let request = request.bearer_auth(&self.api_key).build().map_err(|e| failed(format!("{what}: building the request failed: {}", crate::library_error::message(&e))))?;
        let response = self.client.execute(request).await.map_err(|e| failed(format!("{what}: HTTP send failed: {}", crate::library_error::message(&e))))?;
        let status = response.status();
        let body = response.text().await.map_err(|e| failed(format!("{what}: reading the response failed: {}", crate::library_error::message(&e))))?;
        if super::batch::certainly_refused(status.as_u16()) {
            return Err(RuntimeError::BatchNotSubmitted { provider: "openai".into(), reason: format!("{what}: HTTP {status}: {body}") });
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

    /// The result line for `custom_id` in a batch's output or error file.
    async fn result_line(&self, file_id: &str, custom_id: &str) -> Result<Option<Value>, RuntimeError> {
        let content = self.read(self.client.get(self.url(&format!("/v1/files/{file_id}/content"))), "reading the batch's results").await?;
        for line in content.lines().filter(|line| !line.trim().is_empty()) {
            let entry: Value = serde_json::from_str(line).map_err(|e| failed(format!("a batch result line is not JSON: {e}")))?;
            if entry["custom_id"].as_str() == Some(custom_id) {
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }
}

/// The request's own answer, from its result line: the completion when it
/// succeeded, or the provider's reason when it did not.
fn answer_from_line(line: &Value) -> Result<Value, String> {
    if !line["error"].is_null() {
        return Err(line["error"]["message"].as_str().map_or_else(|| line["error"].to_string(), str::to_owned));
    }
    let status = line["response"]["status_code"].as_u64().unwrap_or(0);
    let body = &line["response"]["body"];
    if status != 200 {
        return Err(body["error"]["message"].as_str().map_or_else(|| format!("HTTP {status}: {body}"), |message| format!("HTTP {status}: {message}")));
    }
    Ok(body.clone())
}

impl BatchApi for OpenAiAdapter {
    fn submit<'a>(&'a self, req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        Box::pin(async move {
            let line = json!({ "custom_id": custom_id, "method": "POST", "url": "/v1/chat/completions", "body": build_request_body(req) });
            let file = reqwest::multipart::Part::bytes(format!("{}\n", super::written_order::NameBeforeContents(&line)).into_bytes())
                .file_name(format!("{custom_id}.jsonl"))
                .mime_str("application/jsonl")
                .map_err(|e| failed(format!("building the batch file failed: {e}")))?;
            let form = reqwest::multipart::Form::new().text("purpose", "batch").part("file", file);
            // The upload creates no batch, so any failure here submitted nothing.
            let uploaded = self
                .read_json(self.client.post(self.url("/v1/files")).multipart(form), "uploading the batch file")
                .await
                .map_err(|error| match error {
                    refused @ RuntimeError::BatchNotSubmitted { .. } => refused,
                    other => RuntimeError::BatchNotSubmitted { provider: "openai".into(), reason: other.to_string() },
                })?;
            let file_id = uploaded["id"].as_str().ok_or_else(|| failed(format!("the uploaded batch file has no id: {uploaded}")))?;
            let batch = self
                .submit_json(
                    self.client.post(self.url("/v1/batches")).json(&json!({
                        "input_file_id": file_id,
                        "endpoint": "/v1/chat/completions",
                        "completion_window": "24h",
                        "metadata": { CUSTOM_ID_KEY: custom_id },
                    })),
                    "creating the batch",
                )
                .await?;
            batch["id"].as_str().map(str::to_owned).ok_or_else(|| failed(format!("the created batch has no id: {batch}")))
        })
    }

    fn find<'a>(&'a self, custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async move {
            // Every page, newest first, until the batch or the end: a batch
            // left unfound would be submitted again.
            let mut after: Option<String> = None;
            loop {
                let mut request = self.client.get(self.url("/v1/batches")).query(&[("limit", "100")]);
                if let Some(after) = &after {
                    request = request.query(&[("after", after.as_str())]);
                }
                let page = self.read_json(request, "listing batches").await?;
                let batches = page["data"].as_array().cloned().unwrap_or_default();
                if let Some(batch) = batches.iter().find(|batch| batch["metadata"][CUSTOM_ID_KEY].as_str() == Some(custom_id)) {
                    return Ok(batch["id"].as_str().map(str::to_owned));
                }
                match (page["has_more"].as_bool(), batches.last().and_then(|batch| batch["id"].as_str())) {
                    (Some(true), Some(last)) => after = Some(last.to_string()),
                    _ => return Ok(None),
                }
            }
        })
    }

    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, batch_id: &'a str, custom_id: &'a str) -> BoxFuture<'a, Result<BatchState, RuntimeError>> {
        Box::pin(async move {
            let batch = self.read_json(self.client.get(self.url(&format!("/v1/batches/{batch_id}"))), "reading the batch").await?;
            let counts = &batch["request_counts"];
            let running = || BatchState::Running { finished: counts["completed"].as_u64(), total: counts["total"].as_u64() };
            match batch["status"].as_str().unwrap_or_default() {
                "validating" | "in_progress" | "finalizing" => Ok(running()),
                "completed" => {
                    for file in ["output_file_id", "error_file_id"] {
                        if let Some(file_id) = batch[file].as_str() {
                            if let Some(line) = self.result_line(file_id, custom_id).await? {
                                return Ok(match answer_from_line(&line) {
                                    Ok(body) => BatchState::Answered(completion_answer(req, &body)?),
                                    Err(reason) => BatchState::Failed(reason),
                                });
                            }
                        }
                    }
                    Ok(BatchState::Failed("the batch completed with no result for this call".into()))
                }
                "failed" => Ok(BatchState::Failed(batch["errors"]["data"][0]["message"].as_str().unwrap_or("the batch failed").to_string())),
                "expired" => Ok(BatchState::Failed("the batch expired before the provider answered it".into())),
                "cancelling" | "cancelled" => Ok(BatchState::Failed("the batch was cancelled".into())),
                other => Err(failed(format!("the batch `{batch_id}` has a status this runtime does not know, `{other}`"))),
            }
        })
    }
}
