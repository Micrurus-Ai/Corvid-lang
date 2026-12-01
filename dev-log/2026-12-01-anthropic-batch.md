# 2026-12-01: `with batch` through Anthropic Message Batches (batch requests BR-3c)

**What shipped.** `AnthropicAdapter` offers its batch API (`llm/anthropic_batch.rs`):
- **Submit:** one request under the call's custom id (`POST /v1/messages/batches`).
- **Check:** `in_progress` and `canceling` are running, with the finished and total counts. `ended` reads the call's line from the results: succeeded is read through `answer_from_message`, the reading an ordinary call uses, now shared; errored, canceled and expired fail with the reason.
- **Find:** refuses by name. Anthropic's batch list cannot be searched by a request's custom id, so a job whose submission ended without a clear answer names the request to look for in the console. It never submits again.

**Found and strengthened.** BR-3a treated every failed submission as one that might have gone through. For Anthropic that would strand a job after a rate limit, and for OpenAI it would cost a needless lookup. A submission the provider certainly refused is now `RuntimeError::BatchNotSubmitted`:
- it is any 4xx other than 408 and 409, and for OpenAI also any failure while uploading the file, which creates no batch;
- the job records the refusal, and the next run submits again directly;
- only an unclear failure (a 5xx, a timeout, a dropped connection) leads to the find, or to Anthropic's refusal.

The check is in a submit-only helper, so a 404 while checking a batch is never read as "not submitted".

**Tests.** `crates/corvid-driver/tests/anthropic_batch.rs`, against a wiremock Anthropic:
- submitted once with the provider's model id and version header, waits through `in_progress`, and takes the answer from the results;
- a 502 on submit is refused by name on the next run and never submitted again;
- a 429 on submit is submitted again on the next run.

With BR-3a and BR-3b, `with batch` is complete for the interpreter. Next is BR-4, the receipt and status through `corvid serve`, then B8, the tour and the invention entry.
