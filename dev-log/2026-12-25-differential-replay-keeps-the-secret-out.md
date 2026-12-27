# Differential replay keeps the secret out

Market-readiness item 529, found with 467 (#1386). Every trace replaces an environment secret (the value of a `*_KEY`, `*_TOKEN`, `*_SECRET` or `*_PASSWORD` variable, 6 characters or more) with `<redacted>`, and since #1352 replay compares a live call and its record both in that redacted form. Differential replay (`corvid replay --model`, `corvid test --from-traces` with a model swap, the shadow daemon, a built program with `CORVID_REPLAY_MODEL`) did not: it compared the live model's answer as it came, which can quote the real secret, with the record that holds `<redacted>`. So a prompt whose answer quoted a secret was reported as diverging when it gave the same answer, and the divergence it kept, `LlmDivergence::live`, held the secret, which every report then printed or wrote. Local model calls (`compare_model_outputs`, used by tensor models, tokenizers, embeddings, rerankers, speech, transcription and media generation) had the same gap.

## What changed

- `replay/mod.rs`, `replay_llm_call` in differential mode: the live answer is put through `RedactionSet::redact_within_value`, the same function that redacts the record and every other live value replay compares, and that redacted form is both what is compared and what is kept in `LlmDivergence::live`. The program still receives the live answer as it came.
- `replay/model_calls.rs`, `compare_model_outputs`: the live outputs go through `RedactionSet::redact_args` (the same function, over a list) before they are compared and kept in `ModelDivergence::live`.

Every other divergence's live side was already redacted: `RunCompletionDivergence` (`complete_run` redacts the result and error first), `SubstitutionDivergence` and `ReplayDivergence` (built from redacted arguments), `MutationDivergence` (redacted rendered text and arguments).

## Where a divergence's live value is printed or written, and what it shows now

All of them read the one report `ReplaySource::differential_report` builds from what the two functions above keep, so each now shows the redacted value:

- `corvid replay --model` (`corvid-cli/src/replay/differential.rs`, `render_llm_divergence` and the local-model list): stderr.
- `corvid test --from-traces` (`corvid-runtime/src/test_from_traces.rs`, the `step … llm … -> …` lines) and its model-swap summary (`corvid-cli/src/test_from_traces/render.rs`, counts only).
- `corvid trace-diff` impact (`corvid-cli/src/trace_diff/impact.rs`) passes the report on.
- The JSON report a built program writes to `CORVID_REPLAY_DIFFERENTIAL_REPORT_PATH` (`Runtime::write_replay_differential_report`, called by `ffi_bridge/state.rs`), which the shadow daemon's native executor reads back (`corvid-shadow-daemon/src/replay_pool/executors.rs`); its interpreter executor takes `replay_differential_report()` directly. Shadow alerts were already redacted as a whole before they leave the daemon (`daemon.rs`).

## Decisions

- **The kept live value is the redacted one, not the real one kept aside.** A report is something people print, write to files and send to dashboards; the rule is that a value holding a secret cannot be printed, logged or put in a report. The redacted form is also what the record holds, so the two sides of a divergence read alike.
- **Built programs need no change of their own.** A built program replays through the same `ReplaySource` (`ffi_bridge/tokio_handle.rs`), reaches `replay_llm_call` through the same dispatch, and writes the report from the same `differential_report`. No `ffi_bridge` file was edited.

## Tested

- `cargo test -p corvid-runtime --test differential_replay_secret`: 3 passed. New: `a_live_answer_quoting_the_secret_matches_its_redacted_record` (recorded with a fake secret set and the model quoting it; a differential replay whose live model gives the same answer reports nothing), `a_diverging_live_answer_is_reported_without_the_secret` (one divergence, live `revoke token <redacted>`; neither the `Debug` form the CLI and `corvid test --from-traces` print nor the JSON `write_replay_differential_report` writes holds the secret), and `a_local_model_output_is_compared_and_kept_without_the_secret` (`compare_model_outputs`, both cases).
- Seen failing before the fix: with the two runtime changes taken out, all three failed, each at the expected assertion (a divergence reported for the same answer; the kept live value held the secret; a local model output reported as diverging).
- `cargo test -p corvid-runtime --lib -- replay redact scrubbed secret`: 70 passed. `--test replay_differential_interp`: 4 passed. `--test test_from_traces_harness`: 10 passed. `--test model_calls`: 0 ran (its tests sit behind a feature this run did not turn on).
- `cargo test -p corvid-driver --test replay_orchestrator`: 11 passed.

## Not tested

- The new both-engines test `a_live_answer_with_a_secret_is_compared_redacted_on_both_engines` in `corvid-codegen-cl/tests/replay_differential.rs` was compiled, not run here: native tests are not run on the shared local build directory. It records with a built binary, then replays that recording on the binary and on the interpreter, once with the same answer (both report nothing) and once with a different one (both report the same divergence, live `revoke token <redacted>`), and checks the binary's written report holds no secret. CI runs it.
- The CLI renderers were not run end to end; they print fields of the report the tests check.
- The whole workspace suite; CI runs it.
