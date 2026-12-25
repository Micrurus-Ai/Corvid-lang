# Replay matches a repair retry by what it answers

Readiness item 409, found with 313 (#1311). [Proposal](../docs/proposals/replay-matches-a-repair-retry-by-what-it-answers.md).

**What was weak.** Replay matched a model call against the recording by its prompt name, model, arguments and exact text. A `with repair N` retry's text holds the words that say why the reply was refused, and #1311 changed those words. So a trace recorded on an earlier release of a call that was retried after breaking a rule stopped at the retry with a divergence, though the program and the model's answers were the same. The stability page promises that a trace from any release from 0.2.0 on replays on every later one.

**What it does now.** `crates/corvid-runtime/src/prompt_repair.rs` holds the retry text's writer, `prompt_repair_rendered` (moved from `lib.rs`, same path and signature), and its reader, `RepairRetry::read`, built from the same three pieces of fixed text. Replay's `llm_call_matches` first compares the text exactly, as before. When that fails and both the recorded and the live text read as retries, it compares the prompt's text (with the same line-ending and retrieval-time allowances any call gets) and the refused reply as a JSON value, and not the refusal's words. Every text that is not a retry on both sides is compared exactly as before.

**Decided here.** Of the three designs in the proposal (compare without the repair text; compare a normalised refusal; record a repair key), the first. It needs no change to the trace, so every old trace gains at once, and no change to either engine's prompt loop. A normalised refusal would parse prose that changes by design, and the old words do not name the rule. A recorded key would need both prompt loops, native's in `ffi_bridge`, to carry the decoder's refusal as data, and old traces would still need the first design. What a key would add is noticing a changed return type, which replay does not notice for any call; filed below.

**Native code.** A built program replays through the same `ReplaySource` (`ffi_bridge/tokio_handle.rs` builds it from `CORVID_REPLAY_TRACE_PATH`), so nothing in `ffi_bridge` or codegen changed. The driver test replays an edited trace in a built binary too.

**Found on the way** (in the PR body for the readiness list):

- Replay does not compare a prompt's declared return type for any call.
- Recorded answers in `answers/` and a durable job's record of a model call are matched by a call's exact text, so a retry recorded before a rewording is not found there.

## Tested

On Linux (WSL), with the fix:

- `cargo test -p corvid-runtime --lib -- prompt_repair replay::tests`: 9 passed, among them 4 new in `prompt_repair::tests` (a retry reads back into what wrote it; the literal retry text releases have written since July reads, and writes back the same; a prompt quoting the marker is read whole; a text that is not a retry is not read as one) and 2 new in `replay::tests` (a retry matches across reworded refusals and a CRLF prompt; another prompt text, another refused reply, a retry against a plain call, and a changed plain prompt all still diverge).
- `cargo test -p corvid-driver --test a_repair_retry_replays_by_what_it_answers`: 2 passed. Each records a repaired call (a reply `between(0, 150)` refuses, then one it keeps), rewrites the retry's refusal to the words releases before #1311 wrote, and replays it, on the interpreter and as a built binary with `CORVID_REPLAY_TRACE_PATH`; then changes the first call's prompt text and holds that the replay diverges.

With the retry match turned off in `rendered_matches` (the old behaviour):

- `replay::tests::a_repair_retry_matches_by_its_prompt_and_refused_reply_not_its_words` failed; the divergence test passed, as it should.
- `a_retry_recorded_in_earlier_words_replays_on_the_interpreter` failed at the replay of the reworded trace.
- `a_retry_recorded_in_earlier_words_replays_as_a_built_program` did not reach the replay: the native build refused to link, because the shared build directory's test-tools library had been rebuilt from another worktree's runtime, twice. So the built program's failure before the fix was not seen; it replays through the same `ReplaySource` function the interpreter's failure shows.

## Not tested

- The full corvid-runtime, corvid-driver and corvid-cli suites, the parity suite and `verify --corpus`: left to CI.
- A trace written by a published release's binary: the compatibility collection (`tests/compatibility/releases/`) holds no trace of a repaired call. The tests use a trace recorded today with the refusal rewritten to the words releases before #1311 wrote.
- Recorded answers and durable jobs across a rewording: not changed, filed.
- Windows and macOS.
