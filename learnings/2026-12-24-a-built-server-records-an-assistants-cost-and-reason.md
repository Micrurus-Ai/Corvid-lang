# A built server records what a run cost and what an assistant said

A program built with `corvid build --target=server` now records the same things on the person's activity as `corvid serve`:

- **`cost_usd`:** what each run spent on models, exact. `unknown_cost_calls` is added when some call's cost is not known; an unknown cost is never counted as $0.
- **`assistant_said`:** for an assistant's call, what the assistant said about it in the call's `params._meta.reason`, cleaned and cut to 500 characters. A call held for the person keeps the reason after the person confirms it. Nothing decides by these words.

The same calls give the same entries on both servers, held by `crates/corvid-cli/tests/an_assistants_cost_and_reason_are_recorded_alike_on_both_servers.rs`.

Not yet: a run the built server stops from outside, either past its time or as a stream whose caller left, shows no cost.
