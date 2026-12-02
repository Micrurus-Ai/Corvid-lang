### Model prices MP-4c: `@budget` holds an agent to its priced bound

The compile-time `@budget` check compared only the costs effects declare, so an agent whose model calls, at their declared prices, came to more than its budget compiled, and the run stopped it partway.

**Now:**
- **The check:** once a program is lowered, each budgeted agent's worst case is priced with `ContractPricing`, the pricing the contract publishes. That is its model calls at their declared prices, each reply schema measured from the IR, plus its tools' declared costs.
- **Over the budget:** a known bound over the `@budget` does not compile. The error has the same code and guarantee (`budget.compile_time_ceiling`) as the effect-cost check, and names the bound, the budget and the prompts it priced.
- **Unknown bounds** compile and are left to the run's own budget check. Examples are a prompt with no `max_tokens`, or the deployment's default model, which a build does not know.
- **Where it runs:** in `lower_driver_file`, after the other post-lowering checks, with the effect registry and imports built from the project's `corvid.toml` as the checker builds them (`DriverTypecheck` now keeps the config).

**Found and fixed:** compiling from source text alone (`compile_to_ir`, `compile_to_ir_with_config`) type-checked and lowered directly, skipping every post-lowering check that a file-backed build runs. A program could be refused from a file and accepted from text. The source-only path now lowers through `lower_driver_file` too, with no modules or model files to load.

**Considered:**
- **Refusing a budgeted agent whose bound is unknown:** refused. At compile time the default model is unknown, so nearly every budgeted program would stop compiling, while the run's check already holds them.
- **Replacing the effect-cost check:** kept both. A declared prompt cost can be a stricter estimate than the priced bound, and neither check may be weakened.

**Proof:** `crates/corvid-driver/tests/priced_budget.rs`:
- a $0.003 budget is refused for two calls bounded at $0.003386, naming both amounts and the prompt;
- a budget of exactly $0.003386 compiles;
- an unknown bound compiles.
