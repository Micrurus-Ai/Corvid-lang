# Replay warns when it serves a result whose secret was replaced

Market-readiness item 467, found with 461 (#1352). Since #1348 and #1352, every trace replaces an environment secret (the value of a `*_KEY`, `*_TOKEN`, `*_SECRET` or `*_PASSWORD` variable, 6 characters or more) with `<redacted>` wherever it appears. When a tool or prompt result held one, replay served the recorded `<redacted>` text with no warning, so the program received something other than what the live run received and the replay looked true. A `Secret` argument echoed by a tool already warned.

## What changed

- **One warning path for both kinds of replaced secret** (`replay/scrubbed_results.rs`). `ReplayScrubbedResults::warn_if_redacted` warns once for a served tool or prompt result that holds `<redacted>`, naming the call and whether it was the result or an error message, and saying the live run received the real value so the replay can differ from it from here on. It goes through the same `warn` as the `Secret`-argument warning: printed to stderr and kept for `Runtime::replay_secret_scrub_warnings`. The warning never holds the secret.
- **Tools**: `unwrap`, which every substituted tool result already passes through, calls it for a result that is not marked as scrubbed. A scrubbed result keeps its own warning and is not warned for twice.
- **Prompts**: `replay_llm_call` calls it for the result it serves in substitute and mutation replay. Differential replay serves the live model's answer, so it does not warn.

## Decisions

- **Told by the `<redacted>` text itself.** The trace keeps no other sign of where a secret was: the writer replaces the text and leaves nothing beside it, and a trace from an earlier release has its secret replaced only when replay loads it. Marking each replaced span at write time would change the trace format for every reader, for no gain the warning needs. A result whose own text was `<redacted>` also warns; that is a warning too many, never a silent replay.
- **Built programs need no change of their own.** A built program replays through the same `ReplaySource` (`ffi_bridge/tokio_handle.rs` builds it with `replay_from`), and its tool and prompt calls reach `replay_tool_call` and `replay_llm_call` through the same runtime dispatch, so the warning reaches its stderr with no `ffi_bridge` edit. The test below runs the binary to show it.

## Tested

- `cargo test -p corvid-runtime --lib -- replay redact scrubbed secret`: 70 passed. New tests: `a_served_result_whose_secret_was_replaced_warns_naming_the_tool` (a trace written today and one from an earlier release, each replayed with the variable set: one warning naming `fetch`, no warning holds the secret), `a_served_result_without_a_secret_does_not_warn`, and `a_result_with_a_replaced_environment_secret_warns_once` (tool result, tool error, prompt result, and a scrubbed result not warned twice).
- `cargo test -p corvid-codegen-cl --test replay_native`: 10 passed, including the new `a_replayed_result_whose_secret_was_replaced_warns_on_both_engines`, which records on the interpreter with a fake secret set, then replays on the interpreter and as a built binary with the variable set. Both are served `hi <redacted>` and warn once naming `greet_string`; the secret is in none of the binary's stdout, stderr or the trace its replay wrote, nor in the interpreter's warnings.
- `cargo test -p corvid-driver --test secret_values`: 3 passed (the `Secret`-argument warning is unchanged).
- Seen failing before the fix: with the runtime change taken out, `a_served_result_whose_secret_was_replaced_warns_naming_the_tool` and the both-engines test failed (no warning was given) and `a_served_result_without_a_secret_does_not_warn` passed. The unit test on `warn_if_redacted` calls the new method, so it was not run before the fix.
- Not run: the whole workspace suite; CI runs it.

## Not tested

- A prompt result through a whole program run: the prompt path is held by the unit test on `warn_if_redacted` and by reading the two call sites, not by a run with a model adapter.
- The interpreter's own stderr is not captured in the test; the warning text kept for `replay_secret_scrub_warnings` is the same string that is printed.

## Found, and not fixed here

- **Differential replay compares a live answer with the redacted record.** `replay_llm_call` in differential mode compares the live model's value, which can hold the real secret, with a record that holds `<redacted>`, so a prompt whose answer held an environment secret is reported as a divergence when it is not one, and the divergence it keeps (`LlmDivergence::live`) holds the live value with the secret in it, which the differential report may then show. Not checked here whether the report prints it. Stronger: compare the live value in its redacted form, as every other comparison does since #1352. Filed for the readiness list.
