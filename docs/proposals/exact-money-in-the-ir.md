# Exact money from source to every reader

**Status:** proposed 2026-12-02. No grammar change. Reviewed and agreed by the Windows backend session (native code generation) on 2026-12-02; its three points are folded into the slices below. Frontend development answered which published fields it reads on 2026-12-02.
**Owner:** backend and AI (Mac session), building all three slices, with the Windows backend session reviewing the native slice.
**Roadmap:** "The IR and the published formats carry money as numbers", in the [backend-ai-roadmap](../backend-ai-roadmap.md), filed by [exact money](model-prices.md#exact-money-em) EM-3.

## The problem

Exact money EM-1 to EM-3 made every amount exact where it is added and compared: a call's cost, the ledger, the interpreter's and native code's budgets, and the compile-time `@budget` check. The amounts are carried between those places as `f64`, though:

```corvid
effect quick_search:
    cost: $0.1

effect slow_search:
    cost: $0.2

@budget($0.3)
agent research(topic: String) -> String:
    ...
```

- **The IR.** `IrAgent.cost_budget`, `IrPrompt.effect_cost`, `IrTool.effect_cost` and `IrModelPrice`'s rates are `f64`. The checker holds `$0.3` as an exact `Decimal`, but the lowering turns it into a float, and the interpreter and native code turn the float back with `Decimal::from_float`.
- **Native code.** The budget is an `f64const` in the generated code, passed to `corvid_budget_scope_begin(bound: f64)`.
- **The published formats.** The ABI's `projected_usd`, an approval's `max_cost_usd` (AST, ABI and contract) and the agent graph's worst cases are `f64`. Lineage's `cost_usd` is `f64`, and `corvid observe show` reads it as one.

Every amount written in source survives this today, because a written amount has at most 15 significant digits and reads back exactly from its shortest float. A *composed* amount does not. A worst case summed from many prompts, or a price multiplied by a large token bound, can have more digits than a float holds. It is then rounded at the boundary between two exact layers, and a budget check on either side of that boundary can disagree with the other. A language that promises exact money must not lose it between its own layers.

## The design

1. **The IR carries `Decimal`.** Money in the IR is `corvid_decimal::Decimal` wherever it is an `f64` today: effect costs, `@budget`, model prices and an approval's `max_cost_usd`. It is lowered straight from the AST's `Decimal` (`DimensionValue::Cost`, since EM-3), so nothing passes through a float between source and runtime. The AST's `ApprovalSpec.max_cost_usd` becomes `Decimal`, read from its digits as `cost:` already is.
2. **Native code carries decimal text.** A money constant goes into the binary's read-only data as its exact decimal text, such as `"0.3"`. The runtime parses it once, with the same parser the interpreter uses (`corvid_budget_scope_begin_text(ptr, len)`), and never receives an `f64` literal. Every `Decimal` has exact decimal text, so no constant can be rounded. Text that does not parse can only come from a compiler bug, and it stops the program with that reason; it never becomes $0 or no budget. The `f64` entry point stays for C hosts, as EM-2 left it, and it reads its number exactly.
3. **Published formats write money through `corvid_decimal::json_number`.** That writes a JSON number when the number reads back as exactly the same amount, and decimal text otherwise, as the AST already does. Every amount a reader sees today keeps its form, and an amount a float cannot hold is written as text instead of being rounded. This applies to the ABI's `projected_usd`, `max_cost_usd`, the graph's worst cases and lineage's `cost_usd`. The application contract already writes decimal strings (`capabilities.cost.bound_usd`, the model price fields) and does not change.
4. **Readers accept both forms.** Lineage, `corvid observe show` and every other reader of `cost_usd` read either a JSON number or decimal text, through `json_number`'s reader, into a `Decimal`. A recording written before this change, with a numeric `cost_usd`, reads unchanged. A reader that shows a float, such as a chart, converts at the edge and never stores the float.

## Across the tiers

- **Backend:** one exact type from source to the runtime. The checker, the interpreter and native code compare the same amount, so a `@budget` check can't pass at compile time and fail at run time, or the other way round, because of a rounding in between.
- **Frontend:** nothing to change. The contract already publishes decimal strings, and frontend confirmed on 2026-12-02 that `"0.000150"` fits it. Two things frontend found:
  - The developer console reads `capabilities.max_cost_usd`, a field the contract no longer has, so it can leave out a known bound. That is frontend's fix: read `capabilities.cost.bound_usd`, keep the decimal text, and show an unknown bound differently from zero.
  - Lineage and `observe show` read `cost_usd` as `f64`. Design point 4 keeps them reading old recordings.
- **AI:** an assistant reading an agent's worst case or a run's spend through the contract or lineage gets the exact amount, so its plan stays within the budget it was given, to the cent.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep `f64` in the IR, since every written amount survives | A composed amount does not, and the boundary is between two exact layers. One rounding there is enough for the checker and the runtime to disagree. |
| Integer micro-dollars in native code | It fixes a precision. A price of $0.075 per million tokens is below a micro-dollar per token. EM settled on `Decimal` for that reason. |
| A scaled `i128` constant in native code | Exact, but it adds a second representation of money with its own scale. The decimal text is the `Decimal`'s own form, parsed by the one parser. |
| Always write decimal text in published formats | It changes the shape of fields that existing readers parse as numbers, for amounts that are already exact. `json_number` changes only the amounts that would otherwise be rounded. |

## Slices

- [x] XM-1 (2026-12-02). The IR carries `Decimal` for effect costs, `@budget` and model prices, lowered from the AST's `Decimal`. The interpreter reads them with no `from_float`, and stream chunk costs and resume tokens are exact too. The priced-budget pass reads the IR's budget. `exact_money_ir` checks twenty-digit amounts through the IR, a budget spent to the last digit, one unit over refused, and the contract's `budget_usd` and `bound_usd` matching the IR's text. An approval's `max_cost_usd` is still `f64` in the AST, so it moves to XM-3 with the published formats.
- [x] XM-2 (2026-12-02). A compiled `@budget` goes into read-only data as its exact decimal text, parsed once (`corvid_budget_scope_begin_text`, `corvid_begin_direct_observation_text`). Each compiled prompt call carries its declared cost as text and charges it when its model's price charges nothing, as the interpreter does. That was found in the Windows backend session's review. Parity tests: a $0.3000000000000000001 call runs under a budget of exactly that and stops one unit under, and an unpriced call's declared $0.2 is its arm's reported spend.
- [x] XM-3. Published formats and readers, and an approval's `max_cost_usd` (AST, ABI and contract): the ABI, the graph and lineage write money through `json_number`. Lineage and `observe show` read a number or decimal text into `Decimal`. The reader refuses a `cost_usd` that is negative or not a finite number by name, as a corrupt recording, never reading it as $0. A test checks that an old numeric `0.1` reads as exactly `Decimal` 0.1, the shortest float text, not 0.1000000000000000055. A test: an old recording with a numeric `cost_usd` still reads, and an amount a float cannot hold is written and read back exactly.
  - [x] XM-3a (2026-12-02). Lineage, `observe` and the usage event. Lineage's `cost_usd` is `Decimal`, written through `json_number` and read with `json_number::spend`. That reader takes a number or decimal text and refuses a negative spend by name; an old numeric 0.1 reads as exactly 0.1. The `llm.usage` event writes its `cost_usd` the same way. A usage event whose cost is not an amount makes the span's cost unknown, where it used to read silently as $0. Drift, incidents, `observe list`, `observe show` and `observe explain` add spends exactly and show them in the compiler's money format (every digit, at least three decimals) instead of rounding to six places. OpenTelemetry carries a number, converted at the edge, and its string attribute carries the exact text. `cost-optimise` is an estimate tool and converts at its edge.
  - [x] XM-3b (2026-12-02). One exact reader for every `$` amount in the grammar: `cost:` had its own exact copy, while `@approval(max_cost_usd: ...)` and `assert cost` went through a float. An approval's `max_cost_usd` is `Decimal` through the AST, the contract, the approval queue, the approver UI payload and the CLI reports. The queue's SQLite store keeps it as exact text in a new `max_cost` column beside the old number, which older rows still read exactly. An eval's `assert cost` compares the trace's exact total with no tolerance. The ABI's budget, projected cost, cost envelope, generated approval limit and cost-at-site are `Decimal` through `json_number`, so every written amount keeps its JSON number and the descriptor hash is unchanged. The approver's host ceiling, which crosses the C interface as a number, is compared exactly. The reviewer's headline shows every digit instead of rounding to cents.
  - [x] XM-3c (2026-12-02). The shadow daemon's budget checks use a replay's actual spend: its `llm.usage` events, read by the one spend reader and added exactly. Before, they added the routing estimates in `ModelSelected`, which are not what was spent. The budget is the IR's exact amount, and alerts write amounts through `json_number`. The burn-rate forecast is an estimate and converts at its edge. A `parallel` arm plan's reported cost stays a number derived from the exact profile, because the arm event is a progress report, not a charge.

## Not in scope

- Currencies other than dollars for budgets.
- Changing the application contract's money fields, which are already decimal strings.
- The developer console's reader, which is frontend's fix.
