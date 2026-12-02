# 2026-12-01: an action that can reach a batch prompt is a durable action (durable action runs DR-1)

**What shipped.**
- **The contract:** the cost tree each action's bound is built from now answers whether the action can reach a `with batch` prompt (`CostTreeNode::reaches_batch`). That action's contract `progress` entry carries `"durable": true`, which is absent when false.
- **`runs kept: <duration>`:** a new server field. It is parsed like `delegation: up_to`, and its length is read by the language's `duration_literal_value` through `corvid_types::run_retention`, the one rule the checker and the lowering share. A duration that is not fixed, such as `7 days`, is `E0730`.
- **`corvid serve` startup:** with a durable action, serve refuses to start without `CORVID_SERVE_DATA_DIR`, without one retention across its servers, or when the durable action requires no sign-in. Each refusal names the action and what to write.
- **Plain POSTs:** a POST to a durable action without `Prefer: respond-async` is `409 respond_async_required`.

**Decisions.**
- `runs kept: 168 hours`, not the proposal's `7 days`. The language refuses `days` as a duration, because a day is not a fixed length, and `delegation: up_to` follows it. A second spelling here would break the one-obvious-way rule. The shape frontend agreed to is unchanged; frontend is told.
- Durability is read from the contract's own analysis, and serve marks its endpoints from the contract, so one decision reaches the contract, the generated client and serve.
- A durable action without a sign-in keeps its durable mark in the contract, so the reason serve refuses it is visible.

**Found and filed.** Four serve test files each copy signing a person in and sending a request. `tests/serve_support` now holds one copy, used by the new test; moving the four onto it is filed as a refactor.

**Tests.**
- `crates/corvid-cli/tests/serve_durable_runs.rs`: the three startup refusals, the contract mark, `E0730`, and the `409`.
- `corvid-types` `run_retention` tests.

**Next.** DR-2: enqueue and run the durable run, with authority rechecked each run.
