### Native code holds a budget to the last digit (XM-2)

A compiled binary passed each `@budget` to the runtime as an `f64` constant, and the runtime turned it back into a `Decimal`. A budget with more significant digits than a float holds was rounded on the way, so a binary could stop where the interpreter runs, or the other way round.

**Now:** every `@budget` goes into the binary's read-only data as its exact decimal text, an immortal string literal. The runtime parses it once with the language's own parser:
- `corvid_budget_scope_begin_text` covers the scope around a call to a budgeted agent;
- `corvid_begin_direct_observation_text` covers an exported agent's own budget.

Text that is not an amount can only come from a compiler bug, and it stops the program with that reason. It never becomes $0 or no budget. The `f64` entry points stay for C hosts, read exactly as EM-2 left them.

**Decisions:** the Windows backend session asked that per-call declared charges take the same path. Native code passes no per-call declared charge: a compiled call's cost comes from the model's price in the runtime, and that price already reaches the binary exactly since XM-1. So the budget bounds are the only money constants native code emits.

**Proof:** `crates/corvid-codegen-cl/tests/parity/budget.rs`, `a_compiled_budget_and_price_hold_to_the_last_digit`:
- at $150.00000000000000005 a million tokens each way, a call costs $0.3000000000000000001;
- a budget of exactly that runs, which a float budget of $0.3 would have stopped;
- a budget one unit in the twentieth place under stops the binary.

All 286 parity tests pass.
