# 2026-12-01: streamed prompts are journaled in a durable job

**What shipped.** The job journal (batch requests BR-1) left streamed prompts out, so a resumed job streamed its answer from the provider again and paid for it twice. `Runtime::call_llm_stream` now looks the call up in the journal under the same `call/model/...` label a whole call uses. A live stream records its whole text, usage and chunk boundaries when it ends. An answer an earlier attempt recorded is served by cutting the text at those boundaries, so the program receives the same chunks it did the first time. The cutting already existed for replay; it is now one helper, `rechunk`, used by replay and the journal alike.

**Decisions.**
- Record at the end of the stream, never chunk by chunk. A stream that fails part-way records nothing, and the next attempt asks again rather than resuming from half an answer.
- Serve the same chunks, not one whole chunk. A program that counts or displays chunks behaves the same on every attempt.
- A served stream records its usage and an `LlmResult` with its boundaries, as a served whole call does, so the run's budget and trace see the call.

**Found and filed.** A served call's usage counts toward `@budget`, as it should, but its trace `llm.usage` event carries its original cost, so spending totals over every attempt of a resumed job count it again. Filed on the backend-ai roadmap: mark served usage as journaled and leave it out of spending totals.

**Tests.** `corvid-runtime` `a_streamed_answer_in_a_durable_job_is_journaled_and_served_in_its_chunks`. A stream that breaks records nothing. A finished stream is served in the same two chunks without asking the provider again, with its recorded usage. A second identical call in the same run is a separate occurrence and asks again.
