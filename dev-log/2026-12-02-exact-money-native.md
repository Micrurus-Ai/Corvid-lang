### Native code holds a budget to the last digit (XM-2)

A compiled binary passed each `@budget` to the runtime as an `f64` constant, and the runtime turned it back into a `Decimal`. A budget with more significant digits than a float holds was rounded on the way, so a binary could stop where the interpreter runs, or the other way round.

**Now:** every `@budget` goes into the binary's read-only data as its exact decimal text, an immortal string literal. The runtime parses it once with the language's own parser:
- `corvid_budget_scope_begin_text` covers the scope around a call to a budgeted agent;
- `corvid_begin_direct_observation_text` covers an exported agent's own budget.

Text that is not an amount can only come from a compiler bug, and it stops the program with that reason. It never becomes $0 or no budget. The `f64` entry points stay for C hosts, read exactly as EM-2 left them.

**Found and fixed (from the Windows backend session's review):** when a prompt's model has no price, the interpreter charges the prompt's declared cost (`uses <effect>` with `cost:`). Native code charged $0. Now each native prompt call carries that declared cost as decimal text too. `corvid_prompt_call_typed` charges it to every open budget for a call its model's price charges nothing, by the interpreter's rule. A compiled binary's spend, and each `parallel` arm's, now matches the interpreter's. The compile-time `@budget` check already counted declared costs, so the gap showed in the spend native code reported, not in which budgets stopped.

**Proof:** `crates/corvid-codegen-cl/tests/parity/budget.rs`, `a_compiled_budget_and_price_hold_to_the_last_digit`:
- at $150.00000000000000005 a million tokens each way, a call costs $0.3000000000000000001;
- a budget of exactly that runs, which a float budget of $0.3 would have stopped;
- a budget one unit in the twentieth place under stops the binary.

`an_unpriced_calls_declared_cost_is_its_spend_in_a_compiled_binary`: two `parallel` arms calling a $0.2 prompt on an unpriced model each report $0.2 in the trace.

All 287 parity tests pass.
