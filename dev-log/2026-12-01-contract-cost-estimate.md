### Model prices MP-4b: the contract publishes each action's cost bound

The contract's `capabilities.max_cost_usd` claimed to be the worst case the checker proved, but it read only the callable's own effect row. It left out every prompt and tool the action reaches, and every model's price, so a page showing it understated the cost.

**Now:**
- **`capabilities.cost`** replaces it, as frontend development answered review item 18:
  - a known bound is `{ "bound_usd": "0.051693" }`, an exact decimal string, `"0"` included;
  - an unknown one is `{ "bound_usd": null, "unknown_because": [{ "kind", "subject", "message" }] }`.
- **What the bound counts:** the cost analysis MP-4a built, priced. That is the model calls, plus each tool and connector step's declared `cost:`, which is money the action can spend, as `@budget` counts it.
- **`capabilities.budget_usd`** is the `@budget` cap, a separate value from the bound.
- **The contract lists `models`,** each with its four per-million prices as exact strings or `null`, and `priced_by`: `declared`, `configured` or `unpriced`.
- **The input price** used for a bound is the dearest of input, cache read and cache write, since a cache write can cost more than a plain input token.
- **`corvid serve` publishes the contract priced as its runtime charges:**
  - the effective prices, the `corvid.toml` override included, reported as `configured`;
  - the runtime's default model, so a prompt that names none has a known bound when its model is priced.
  - It reads `Runtime::model_prices`, the one price lookup, and the new `model_price_is_configured`, which `model_prices` now uses itself.
- **The assistant's view** (`corvid-ai.json`) carries the same `cost`, so an assistant weighs an action by the figure a person sees.
- **Each reply schema** is counted from the IR with `corvid_prompt_format::reply_schema`, the schema the runtime sends.
- **The contract analysis gets the program's imported modules,** so a call into one is costed there instead of being unknown.

**Found by CI before merging:** the first version measured reply schemas by lowering the IR inside the contract builder, with the single-file lowering, on a file the driver had already augmented with imported types. A program that imports a module made the compiler panic, so `corvid serve` failed to start for it. Now the driver measures the schemas from the program lowered as a build lowers it (`lower_driver_file`, with its modules), before the contract adds imported types. Where nobody has measured them, a structured reply's bound is unknown (`reply_schema_not_measured`), never counted as nothing.

**Decided:**
- **Tool costs:** a tool's declared cost is part of the bound. Leaving it out would understate an action that charges a card or calls a paid API.
- **The agent's own effect row is not part of the bound:** it says what the agent may use, not what it spends. The test that expected an agent's `uses ask` row to show $0.05 now calls a $0.05 tool.
- **The `@approval` policy's `max_cost_usd`** is a different value, the approved spending limit, and keeps its name and meaning.

**Told:** frontend development. The developer console's cost badge read `caps.max_cost_usd` and moves to `capabilities.cost`; until it does, it shows no estimate.

**Proof:** `crates/corvid-driver/tests/contract_cost.rs`:
- a bounded priced action's exact bound and budget;
- an unknown bound's structured reasons;
- the models list with exact prices;
- a served contract priced with configured prices, at twice the declared model cost;
- the assistant's view carrying the same bound.

The ABI's 194 tests, the driver's 255 and the CLI's 434 unit tests pass.

**Next:** MP-4c, the compile-time `@budget` check, priced with the same bound.
