# 2026-12-01: `with batch` through the OpenAI Batch API (batch requests BR-3b)

**What shipped.** `OpenAiAdapter` offers its batch API (`llm/openai_batch.rs`):
- **Submit:** the call's chat completion request is uploaded as a one-line JSONL file (`POST /v1/files`, purpose `batch`), and a batch is created over it with a 24-hour window. The call's custom id goes in both the line and the batch's `metadata.corvid_custom_id`.
- **Find:** lists batches newest first, page by page until the custom id or the last page. A batch left unfound would be submitted again, so it never stops early.
- **Check:** `validating`, `in_progress` and `finalizing` are running, with the provider's counts. `completed` reads the call's line from the output file, or from the error file. `failed`, `expired` and `cancelled` fail with the reason. A status this runtime does not know is an error, never taken as running.
- **The answer:** read through `answer_from_completion`, the reading an ordinary call uses, now shared. A structured answer goes through the same strict-mode schema.

**Decisions.**
- `BatchApi::check` takes the original request, so a batch answer is read against the request's own schema, never a second reading.
- A declared model forwards the request with the provider's id. The uploaded line carries `gpt-4o-mini`, not the declared name.

**Tests.** `crates/corvid-driver/tests/openai_batch.rs`, against a wiremock OpenAI:
- a job submits once, waits through `in_progress`, and takes the answer from the output file;
- a batch is found by its custom id on a later page, and none is found after the last page;
- a request that failed inside a completed batch fails with the provider's reason.
