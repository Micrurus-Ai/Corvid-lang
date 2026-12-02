### The IR carries money exactly (XM-1)

Exact money EM-1 to EM-3 made amounts exact wherever they are added and compared. Between those places the IR carried them as `f64`, and the interpreter turned each float back into a `Decimal`. A written amount survived that, but an amount with more significant digits than a float holds did not. Now the IR carries `Decimal` from the source to the runtime ([proposal](../docs/proposals/exact-money-in-the-ir.md), agreed with the Windows backend session).

**Now:**
- **The IR is exact.** These fields are lowered straight from the AST's `Decimal`, never through a float:
  - `IrTool.effect_cost` and `IrPrompt.effect_cost`;
  - `IrAgent.cost_budget`;
  - `IrModelPrice`'s rates.
- **Arm profiles are exact.** A `parallel` arm's worst case sums exactly, and is held at the largest amount if it overflows, as the cost analysis does.
- **The interpreter reads them directly.** Budgets, effect costs and stream chunk costs are `Decimal`, and the float-to-decimal conversion (`exact_amount`) is gone. A resume token writes each chunk's cost as a number when that reads back exactly and as decimal text otherwise, and it still reads old numeric tokens.
- **Declared prices are exact on their way to native binaries.** `DeclaredPrice` is `Decimal`, and its JSON is a number where exact and decimal text otherwise, through `corvid_decimal::json_number`. That module gained `option` and `option_pair` for optional amounts and batch price pairs.
- **One source for the budget.** The priced-budget pass reads the IR's budget instead of finding the agent's cost constraint again in the AST.

**Still to come:** native code keeps a number derived from the exact amount at its boundary until XM-2. The ABI, arm plans and the shadow daemon do the same until XM-3. Each of those places is marked.

**Proof:** `crates/corvid-driver/tests/exact_money_ir.rs`, with amounts of twenty significant digits:
- the IR carries each amount as written;
- a budget spent to the last digit runs;
- one unit in the twentieth place over does not compile;
- the contract's `budget_usd` and a tool-only agent's `bound_usd` are the same text as the IR's amounts.

Also: `json_number` option and pair tests, an exact `DeclaredPrice` round trip, and the parallel-profile tests comparing exactly instead of within `1e-9`.
