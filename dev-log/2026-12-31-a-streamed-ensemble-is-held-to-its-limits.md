# A streamed ensemble is held to its limits

Found by the automated review on #942 and #857, never answered until now. A streamed prompt with an `ensemble` and `with min_confidence` or `with max_tokens` was checked against the declared confidence and no tokens in a built program, so the limits never held. The native ensemble wrote the winning answer and returned before it filled in the answer's confidence and tokens, which the stream reads to hold its limits. The interpreter takes the lowest member's confidence times the share that agreed (the escalated model's own when one decided), and every answer's tokens together, then holds both limits.

## Confirmed

A test runs a three-member ensemble where two agree, as a stream of text and as a stream of typed items, with `with min_confidence 0.8` and with `with max_tokens 12`. The interpreter fails each stream ("stream confidence floor breached: actual 0.667 below required 0.800", and the token limit with three answers together). Before the change, the built binary ran the first case to the end.

## What changed

- The native ensemble computes its confidence and tokens as the interpreter does and writes them where the stream reads them.
- How an answer's tokens are counted (the provider's count, or an estimate from its text) was a closure in the single-prompt path; it is now one closure both paths call.

## After review

The automated review found the rule written twice: the interpreter computed the ensemble's confidence and tokens in `interp/prompt/voting.rs`, and this change computed them again in native code. The rule is now one function, `corvid_runtime::ensemble::ensemble_measure`, which both call, with a unit test that covers the escalated case. The interpreter's answers are unchanged.

## Tested

On macOS:
- The new test fails before the change and passes after, for all four cases, with the same reason on both tiers.
- Every other test in `native_prompt_streams` (26 in all), `native_prompt_json`, the CLI's ensemble tests and the runtime's bridge tests pass.

## Not tested

Windows and Linux, which CI runs.
