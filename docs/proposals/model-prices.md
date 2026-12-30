# Model prices: every model call has a real cost

**Status:** proposed 2026-11-30. The owner chose the price source the same day: the model declaration, as recommended. Posted for frontend review as item 18 of [the review brief](frontend-review-2026-11-27.md), since the prices appear in the application contract. No new grammar productions: the fields use the existing `model_field ::= IDENT ':' dimension_value` form and its `$ NUMBER` value.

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

- **Every tier prices a call the same way.** The cost of a call is its reported prompt tokens times the input price, plus its completion tokens times the output price, divided by a million, in dollars. (Today the run-time cost path adds `f64` dollars on every tier; exact decimal amounts are filed on the backend roadmap.) The interpreter and native code read the price from the same declaration, so the budget stop, the ledger, lineage and `observe` agree.
- **Both prices or neither.** One without the other is a compile error, naming the missing field.
- **One spelling.** The per-million fields replace the per-token `cost_per_token_in` and `cost_per_token_out`, in the declaration and in `corvid.toml` alike. An old name is refused with an error that names the new field and the price per million, never ignored.
- **The override is the existing table, documented.** A `corvid.toml` `[llm.models.<model>]` entry, with the same two fields, overrides a declared price for a deployment. `corvid run` reads it from the program's own directory, not the working directory. A native binary still reads it from the directory it starts in, until a deployed binary names where its configuration lives (filed on the backend roadmap). A compiled binary carries its declared prices, so starting it elsewhere never loses them.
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

- [x] MP-1. Built 2026-11-30. The fields, the pair rule and the retired names, in the checker (`checker/model_prices.rs`) and the `corvid.toml` catalog, from one set of names (`corvid_ast::model_price`). Declared prices are kept apart from the routing catalog, so a price changes what a call costs and never which model it reaches: the catalog's failover accepts any unconstrained candidate, and a declared model joining it would have created failover paths no one chose (filed). The contract part moves to MP-4. Proof: checker tests, catalog tests, the interpreter's budget stopped by a declared price, and native binaries priced from source, with a `corvid.toml` override. Original scope: the two fields on `model`, with the pair rule, in the checker and the IR; the per-token names refused in the declaration and in `corvid.toml`, naming the new fields. Each tier registers declared prices with the model catalog, so a call's cost is real. The interpreter gets this through `register_declared_model`. Native builds register declared models at start, the gap the Mac session filed for E1b. `corvid.toml` prices override declared ones, read from the project.
- [x] MP-2. Built 2026-11-30, as designed below, except that the unknown-cost record moves to MP-3. Compile time: `E0256`, found from the cost analysis's own tree and `PromptDecl::named_models()`. Run time: `Runtime::require_billed_price`, asked by native code in `llm_dispatch` when a budget scope is open (`observation_handles::budget_open`) and by the interpreter at each place it sends a call (a prompt, a stream, each ensemble member, the judge) when a budget is open. The provider table's `billed` is held equal to `corvid_types::UNBILLED_MODEL_PROVIDERS` by a test. Original scope: a `@budget` agent that reaches an unpriced hosted model does not compile. A budgeted call to a model chosen at run time is refused at the call. An unpriced call outside a budget is recorded as unknown, not $0.
  Design, written 2026-11-30 before building:
  - **Which models need a price.** Every provider in the runtime's provider table bills per token except Ollama, which runs where the program runs. A table entry gains `billed`, and `openai-compat` counts as billed: it may be a paid service or a local server, and the source says which by declaring a price, `$0` included. Nothing is assumed free that the source did not say is free.
  - **At compile time.** The cost analysis already lists every model a prompt can reach (`dearest_local_model`: route arms, ensemble members, progressive stages, rollout, adversarial roles, `escalate_to`). MP-2 reads that one list. A prompt in a `@budget` agent's call tree that can reach a declared model with a billed provider and no price is an error, naming the model, the agent and the two fields.
  - **At run time.** A prompt that names no model is served by `CORVID_MODEL` or the runtime's default, which the checker cannot see. A call made under an open budget, to a billed provider's model with no price from the declaration or `corvid.toml`, is refused before it is sent, naming the model and the fields. It is never sent and recorded at $0. The test mock and local models are not billed providers, so tests and offline runs are unaffected.
  - **Outside a budget.** An unpriced billed call runs, and its cost is recorded as unknown (MP-3 carries it into `llm.usage`, the ledger and lineage), never as $0.
- [x] MP-3. Built 2026-12-01, as designed below, with the flag named `cost_known`, not `priced`: a call to a model whose provider bills nothing (Ollama, a test mock) is known to cost $0, while an unpriced call to a billed provider's model is unknown.
  - **The record:** `LlmUsageRecord.cost_known`; the `llm.usage` event's `cost_known` and `prices`, the per-million rates (`CallPrices::per_million_json`).
  - **Totals:** `unknown_cost_calls` in the ledger's totals and the `observe` summary, which leave those calls out of `cost_usd`.
  - **Lineage:** a span's `cost_known`, left out when true, so old lineage reads unchanged, and rendered as `cost=unknown`.
  - **Original plan:** the record. `llm.usage` carries the prices the cost was computed from, and `corvid observe` and lineage show unknown as unknown.
  Design, written 2026-11-30 before building:
  - **One flag beside the amount.** About 70 files read `cost_usd`, so its type stays a number of dollars: the known spend, $0 when nothing is known. Beside it, every record gains `priced`: `LlmUsageRecord`, the `llm.usage` event, and each lineage span with model usage. A reader that shows a cost reads `priced` first, so $0 is never shown for an unknown cost.
  - **Where the cost came from.** `llm.usage` carries `prices`: the per-million rates the cost was computed from (the cache rates when B6c's apply), or `null` when the call was unpriced. A replay or an audit recomputes the cost from the event alone.
  - **Totals say what they do not know.** `LlmUsageTotals` and the `corvid observe` summary gain `unpriced_calls`. A total reads "$0.42, plus 3 calls of unknown cost", never "$0.42" alone, and a lineage group sums its known spend and counts its unpriced calls.
  - **Old traces still read.** `priced` and `prices` are read with defaults: a trace recorded before MP-3 has neither, and reads as priced at its recorded `cost_usd`, as it was.
  - **Not here:** exact decimal money (filed on the backend roadmap), and the contract's estimate (MP-4).
- [x] MP-4. The contract and the frontend's cost estimate, with frontend development. Built 2026-12-01 as MP-4a to MP-4c, below.
  Frontend development answered review item 18 on 2026-11-30, so MP-4 is built to it:
  - each model's prices are two exact decimal strings, in dollars per million tokens;
  - a served contract carries the deployment's effective rates, the `corvid.toml` override included, so the page and the runtime price a call the same way;
  - unknown is told apart from an explicit zero;
  - each action publishes one model-cost upper bound, for the page and an authorized assistant alike. The compiler sets the token and call bounds, and the contract applies the runtime's own pricing. "Up to $X" is shown only when everything the action can reach is bounded and priced; otherwise the bound is unknown;
  - a configured spending cap and the actual charge after a run are separate values from the bound.
  Design, written 2026-11-30 before building:
  - **What is wrong today.** `capabilities.max_cost_usd` is documented as the worst case the checker proved, but it is only the callable's own declared effect row. It leaves out every prompt the action reaches and every model's price. A page that shows it understates the cost. MP-4 replaces it; it is not kept beside the new bound, because two cost figures that disagree are worse than one.
  - **The bound of one prompt call.** Input tokens times the input price, plus output tokens times the output price, with the cost analysis's own multipliers for repair, tool turns, ensembles, progressive stages, adversarial roles and judges (`effect_node_for_prompt`, one place).
    - **Output tokens:** the `max_tokens` the runtime sends to the provider, so the provider cannot exceed it: the prompt's own, else, since 2026-12-29, the limit of the model the call goes to.
    - **Input tokens:** bounded by bytes. Every tokenizer of the supported providers produces at most one token per byte of UTF-8, so the rendered prompt's byte length is a sound bound where a characters-over-four estimate is not. The fixed text is counted exactly; each argument rendered into it needs a declared maximum length (`where len(x) <= N`, at most 4 bytes a character); a fixed per-message allowance covers the chat framing.
    - **The price:** the model's declared per-million prices, as exact decimals (EM-3). A prompt that can reach several models is bounded by the dearest one.
  - **Known or unknown, never guessed.** An action's bound is the sum over its worst-case path, as `@budget` computes it, and is known only when every prompt on that path is bounded and priced and every loop is bounded. Otherwise it is unknown, and the contract says why: the first prompt with no `max_tokens`, the argument with no maximum length, the model with no price, or the loop with no bound. A billed model with no price is unknown, never $0; a model whose provider bills nothing (Ollama) costs a known $0.
  - **The contract fields.**
    - `capabilities.cost`, as frontend development answered on 2026-11-30:
      - **Known:** only `bound_usd`, an exact decimal string, `"0"` included for a known zero: `{ "bound_usd": "0.0123" }`.
      - **Unknown:** `bound_usd` is `null` and `unknown_because` is a nonempty list of reasons, each with a `kind` (`no_max_tokens`, `no_max_length`, `unpriced_model`, `unbounded_loop`), a `subject` and a human-readable `message`: `{ "bound_usd": null, "unknown_because": [{ "kind": "no_max_tokens", "subject": "summarize", "message": "Prompt summarize has no max_tokens." }] }`.
      - **`subject`** is the declaration's qualified ID or the compiler's existing symbol reference where one exists, so an editor links to the right `summarize` when two modules use the name.
      - **The list** is in a deterministic order, with repeated causes removed. A client shows `message` for a `kind` it does not know, so a new kind never breaks an older page.
    - `models`: one entry per declared model: `name`, `provider`, the four per-million prices as decimal strings or `null`, and `priced_by`: `declared`, `configured` (`corvid.toml`) or `unpriced`.
    - `corvid serve` publishes the contract with the deployment's effective prices, the `corvid.toml` override included, and the bound recomputed from them, so the page, an assistant and the runtime price a call the same way.
    - A spending cap (`@budget`) and a run's actual charge stay separate values: the cap is `capabilities.budget_usd`, and the charge is on the run's status (FP-2) and the activity log (AA-1).
  - **The three tiers.**
    - **Backend:** the compiler already holds the cost tree, the models and the bounds; MP-4 adds prices and the input bound to it, and `@budget` gains the same numbers.
    - **Frontend:** the page shows the exact string, "Up to $0.0123", beside an action's button, or the first reason's `message`; the developer console lists every reason without parsing English. A page that rounds rounds up (`$0.0123` shows as `$0.013` at three places), since rounding down would understate the compiler's bound.
    - **AI:** an authorized assistant sees the same bound on each declared action, so it can choose a cheaper action or ask the person first.
  - **Alternatives considered.**
    - Estimating input tokens as characters over four: refused, it under-estimates, and an "up to" figure must never be exceeded.
    - A provider tokenizer per model: exact, but it would need every provider's tokenizer at compile time, and the byte bound is already sound.
    - Keeping `max_cost_usd` for compatibility: refused, it is wrong. Its one frontend reader, the developer console's cost badge (`crates/corvid-abi/src/dev_console.rs`), moves to `capabilities.cost` when MP-4b lands and shows no estimate for an older contract without it. The `@approval` policy's `max_cost_usd` is a different value, the approved spending limit, and keeps its name and meaning.
    - One `unknown_because` sentence: replaced by the structured list at frontend development's review, so the console and editor need not parse English.
  - **MP-4a in detail**, written 2026-11-30 after the review:
    - **Bounds first, prices later.** The compiler records, on each prompt node of the cost tree, the model calls one run of the prompt makes: for each call, the model (a named one, one of several for `route` and `rollout`, or the deployment's default when the prompt names none), an input token bound and an output token bound. A priced bound is then computed from the tree and a price table, which is how the frontend asked for it: the compiler sets the token and call bounds, and the contract applies the runtime's pricing. `corvid serve` prices with the deployment's effective prices and its default model; `corvid build` prices with declared prices only, so a prompt on the default model is unknown there, with that reason.
    - **The tree's worst case**, as `@budget` computes it: a sequence adds, a branch takes its dearer side, a bounded loop multiplies, an unbounded loop is unknown (`unbounded_loop`). A choice among models takes the dearest.
    - **The input bound of one call**, in bytes of UTF-8, at one token per byte at most:
      - the template's fixed text and system messages, exactly;
      - each `String` argument it renders, at 4 bytes for each character its `where len(x) <= N` allows;
      - each other argument, in its JSON form: `Int` and `Bool` exactly by their widest value, a `Float` at its longest printed form, and a record or list only when every part is bounded;
      - the output schema sent with a structured result, exactly;
      - a fixed allowance per message for the chat framing.
    - **Unknown inputs.** An argument with no maximum length (`no_max_length`), a conversation history (`unbounded_history`), an image (`image_input`), and a prompt that calls tools, whose results go back to the model (`tool_results`), make the call's input unknown. The output is unknown without `max_tokens` (`no_max_tokens`).
    - **Reasons** carry the declaration's qualified ID as `subject`, are kept in source order, and are deduplicated.
  - **MP-4a built 2026-12-01**, as detailed above, with two more unknown kinds: `reply_fed_back` (repair and the judged guard send the model's reply back, and a reply has no byte bound) and `model_chosen_at_run_time` (capability routing, and the default model when the pricer does not know it). The reply schema's tokens are counted by the pricer, where the IR builds the schema.
  - **MP-4b built 2026-12-01.** `capabilities.cost`, `capabilities.budget_usd` and the contract's `models`, priced by `corvid serve` with the runtime's effective prices and default model. The bound also counts each tool and connector step's declared `cost:`, which is money the action spends as `@budget` counts it, and takes the dearest of the input and cache prices for input tokens.
  - **MP-4c built 2026-12-01.** After lowering, a budgeted agent whose priced bound (`ContractPricing`, declared prices, schemas measured from the IR) is known and over its `@budget` does not compile, with the effect-cost check's code and guarantee. An unknown bound is left to the run. The source-only compile path now runs the post-lowering checks too.
  - **Slices.** MP-4a: the bound in the cost analysis, with the prompt input bound and the unknown reasons, and tests. MP-4b: the contract fields and `corvid serve`'s effective prices, with the frontend told. MP-4c: `@budget` uses the priced bound, so a budgeted agent's worst case includes its model calls.
  - **Found while designing:** when a provider reports no usage, the interpreter charges a characters-over-four estimate (`effect_compose::estimate_tokens`), which can charge a budget less than the call cost. Filed on the backend roadmap.

## Exact money (EM)

Planned 2026-11-30, from the backend roadmap's "Money is `f64` in the run-time cost path". A call's cost, the ledger and the run-time budget check add floating-point dollars, so a long run can drift and a budget compares with a tolerance, in a language that promises exact `Decimal` and checked arithmetic.

**The design.**
- **One exact type.** Costs are `corvid_decimal::Decimal`, the type behind the language's own `Decimal`, so there is no second money type.
- **Amounts enter exactly.** A written amount (`$0.15`, `@budget($0.50)`) is read into the runtime through `Decimal::from_float`, which takes the shortest decimal that reads back as the parsed number, so the amount is exactly what was written. That is why the parser can wait: its `f64` is read back exactly at the boundary.
- **Exact arithmetic after that.** A call's cost is its tokens times the per-million rate, divided by a million: an exact shift of scale, never rounded. Sums are checked additions; an overflow is an error, never a wrap.
- **The budget compares exactly.** `used > budget` with no tolerance. The message prints both amounts exactly.
- **Outside, as today.** Reports and JSON keep `cost_usd` as a number for existing readers, derived from the exact amount, and gain the exact amount as a decimal string where a reader needs it. The contract (MP-4) carries decimal strings, as frontend review item 18 answered.

**Slices.**
- [x] EM-1. Built 2026-11-30.
  - **Prices:** `CallPrices` holds exact per-million amounts, built from a declaration's per-million price or a catalog entry's per-token price.
  - **A call's cost:** `CallPrices::cost` multiplies each rate by its tokens, adds them, and moves the point six places. The result is exact, at the amount's own scale. A price written past 22 decimal places is the one case rounded, at the 28th place.
  - **Overflow:** `model_call_cost` returns `Result`. A cost past an exact amount is recorded as unknown, never as $0.
  - **The ledger:** each usage record's `cost_usd`, the totals and the `observe` summary are exact. A call whose cost would carry a total past an exact amount is counted with the unknown-cost calls.
  - **The interpreter:** budgets, spend, enclosing budgets and each prompt's cost are exact. `charge_cost` compares with no tolerance, and so does the fan-out's up-front check, which had used one of `1e-12`. A spend past an exact amount is an error.
  - **Outside:** reports, JSON, lineage and `BudgetExceeded` keep their numbers, now read from the exact amount.
  - **Original plan:** the runtime and the interpreter: `CallPrices` and declared prices as `Decimal` per million, `model_call_cost` exact, the ledger's totals exact, and the interpreter's budgets (`charge_cost`, enclosing budgets) compared exactly.
- [x] EM-2. Built 2026-11-30.
  - **Exact spend:** the native observation scopes keep each spend and budget as `Decimal`. `record_llm_usage` takes the exact cost that `model_call_cost` gives, and an arm's `Spend` is exact.
  - **Overflow stops the run:** a spend past what `Decimal` holds passes every budget, so the program stops rather than wrap. The C interface reads that spend as infinite.
  - **The C edge:** a budget handed in as a number, from compiled code or a C host, is read exactly. One that is not a finite number holds to nothing. `corvid_observation_cost_usd` and the trace still report a number, now derived from the exact amount.
  - **Original plan:** native code: the observation scopes' spend and bounds (`observation_handles`) as `Decimal`, so a compiled binary's budget stop is exact too.
- [x] EM-3. Built 2026-11-30.
  - **Read as written:** `$0.15` in source is `Decimal` from its digits, never through a float. The AST's `DimensionValue::Cost` is `Decimal`, and so are config defaults.
  - **The cost analysis:** every worst case (`cost`, `tokens`, `latency_ms`) adds and multiplies exactly. A worst case past what `Decimal` holds is held at the largest amount, an over-estimate that every budget refuses; a budget bound must never under-estimate.
  - **The budget check:** `@budget` compares with no tolerance, and so do the composition-law checks, which had used `1e-9`.
  - **One money format:** budget errors, `corvid cost` and `corvid graph` all use `format_numeric_dimension`, which shows every digit and at least three decimals. Before, a budget error rounded to four places, so a $0.00002 cost read as `$0.0000`.
  - **On the wire:** the AST's JSON keeps a cost as a number when the number reads back as exactly the same amount, and writes decimal text otherwise (`corvid_decimal::json_number`). The ABI, the contract, the graph document and the IR carry numbers derived from the exact amounts.
  - **Original plan:** the compile-time check: the AST's `Cost` and the cost analysis as `Decimal`, so `@budget` adds worst cases exactly.

**Alternatives.** Integer micro-dollars are exact but fix a precision: a price of $0.075 per million is 0.000000075 a token, below a micro-dollar, and an integer of nano-dollars overflows in long runs. Arbitrary-precision rationals are exact but slow, and print awkwardly. `Decimal` is exact to 28 places, with a 38-digit coefficient, is checked, and is already the language's.

## Non-scope

- Prices that change within a run, tiered or batch pricing, and cached-token discounts beyond the two cache fields the usage already carries. These are later fields on the same declaration.
- Non-dollar currencies for budgets.
