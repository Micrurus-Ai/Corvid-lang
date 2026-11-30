# Model prices: every model call has a real cost

**Status:** proposed 2026-11-30. The owner chose the price source the same day: the model declaration, as recommended. Posted for frontend review as item 17 of [the review brief](frontend-review-2026-11-27.md), since the prices appear in the application contract. No new grammar productions: the fields use the existing `model_field ::= IDENT ':' dimension_value` form and its `$ NUMBER` value.

## The problem

A model call's cost comes from the runtime's model catalog, and only one undocumented thing fills it outside tests. That is a `corvid.toml` table, `[llm.models.<model>]`, with per-token prices `cost_per_token_in` and `cost_per_token_out`. Each tier finds it at start by walking up from the working directory. (Corrected 2026-11-30, when building MP-1 began: the first draft said nothing prices a model outside tests.)

- **The source drops its price.** The `model` declaration documents the same two fields, and the parser accepts them, but lowering drops them. A price written where the budget is written does nothing.
- **A price can vanish.** A binary started outside the project directory finds no `corvid.toml`, so its prices vanish without a sign.
- **A forgotten price looks the same as a free call.** A model the table does not name costs $0, with nothing to tell the two apart.

So for nearly every program, `llm_dispatch` records live model calls at $0 on both tiers:

- the run-time `@budget` stop, on the interpreter and natively, never trips;
- the usage ledger, lineage, `corvid observe` and each fan-out item's cost all report $0;
- an assistant shown an action's cost sees nothing.

The compile-time `@budget` check still works, because it adds the declared effect costs (`cost: $0.01`). But no actual spend exists for anything to be held to, so the run-time half of every budget is dead against a real provider. Corvid's own pitch, budgets an agent cannot pass, rests on it.

## The design

A hosted model declares what it costs, as providers publish it, per million tokens:

```corvid
model fast:
    provider: openai
    name: "gpt-4o-mini"
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60

model careful:
    provider: anthropic
    name: "claude-sonnet-5-5"
    input_cost_per_million: $3.00
    output_cost_per_million: $15.00

@budget($0.50)
agent triage(ticket: Ticket) -> Verdict:
    return classify(ticket)
```

- **Every tier prices a call the same way.** The cost of a call is its reported prompt tokens times the input price, plus its completion tokens times the output price, divided by a million, in exact decimal arithmetic. The interpreter and native code read the price from the same declaration, so the budget stop, the ledger, lineage and `observe` agree.
- **Both prices or neither.** One without the other is a compile error, naming the missing field.
- **One spelling.** The per-million fields replace the per-token `cost_per_token_in` and `cost_per_token_out`, in the declaration and in `corvid.toml` alike. An old name is refused with an error that names the new field and the price per million, never ignored.
- **The override is the existing table, documented.** A `corvid.toml` `[llm.models.<model>]` entry, with the same two fields, overrides a declared price for a deployment. It is read from the program's project, not the working directory. A compiled binary carries its declared prices, so starting it elsewhere never loses them.
- **A budget must be enforceable.** A `@budget` agent that can reach a call to a declared hosted model with no prices does not compile. The error names the model and the two fields, so a budget is never silently unenforced. A local model (`ollama`, an `import model` file) costs nothing and needs no price.
- **A model chosen at run time is refused under a budget.** That covers a prompt with no route, which takes `CORVID_MODEL`, and a `model:` id with no declaration. The checker cannot price these. A budgeted agent's call to such a model is refused at the call, naming it, rather than recorded at $0. A program without budgets records its cost as unknown, never as $0.
- **The record says where a price came from.** `llm.usage` carries the cost and the declaration's prices, so a replay or an audit can recompute it.

## Three tiers

- **Backend:** run-time budgets work against real providers. The usage ledger, lineage and `observe` report real cost.
- **Frontend:** the application contract lists each model's prices, so a page can show an action's estimated cost before a person runs it, from the action's worst case and the prices.
- **AI:** an assistant calling an action sees the same estimate, and the budget stops it at the same point as a person. The price is in source, so it is never something the assistant can change.

## Alternatives considered

| Alternative | Why not, or why not alone |
| --- | --- |
| Prices in `corvid.toml` only, as today | A deploy can change them without a code change, but the price is then invisible where the budget is written, two copies of one app can disagree about what an agent may spend, and a binary started elsewhere loses them. Kept as the override, not the source. |
| A built-in table of known provider prices | Nothing to write, but prices change and the table goes stale silently. A budget would then be enforced against last month's price with no sign of it. It could pre-fill a declaration (`corvid models price gpt-4o-mini`), never be read at run time. |
| Keep the existing per-token fields (`cost_per_token_in: $0.00000015`) | One spelling already exists, which counts for it. But a price with seven zeros is easy to get wrong by a factor of ten, and it is not how providers publish prices. The per-million fields replace it rather than sit beside it, so there is still one way to say it. |
| A new phrase (`price: $3 per million input tokens`) | Reads well, but adds grammar both sides must parse for what two plain fields say. |
| Keep $0 and document it | A budget that cannot trip is the failure mode the language exists to remove. |

## The decision

**Decided by the owner on 2026-11-30:** the price lives on the model declaration, as recommended, with `corvid.toml` as a possible later override. MP-1 to MP-3 change nothing the frontend reads and are built now. MP-4, the contract fields, waits for frontend review.

## Slices

- [ ] MP-1. The two fields on `model`, with the pair rule, in the checker and the IR; the per-token names refused in the declaration and in `corvid.toml`, naming the new fields. Each tier registers declared prices with the model catalog, so a call's cost is real. The interpreter gets this through `register_declared_model`. Native builds register declared models at start, the gap the Mac session filed for E1b. `corvid.toml` prices override declared ones, read from the project.
- [ ] MP-2. A `@budget` agent that reaches an unpriced hosted model does not compile. A budgeted call to a model chosen at run time is refused at the call. An unpriced call outside a budget is recorded as unknown, not $0.
- [ ] MP-3. The record. `llm.usage` carries the prices the cost was computed from, and `corvid observe` and lineage show unknown as unknown.
- [ ] MP-4. The contract and the frontend's cost estimate, with frontend development.

## Non-scope

- Prices that change within a run, tiered or batch pricing, and cached-token discounts beyond the two cache fields the usage already carries. These are later fields on the same declaration.
- Non-dollar currencies for budgets.
