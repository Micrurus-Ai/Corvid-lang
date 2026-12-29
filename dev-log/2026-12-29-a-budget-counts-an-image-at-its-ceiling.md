# A budget counts an image at its model's ceiling

Readiness 400, slice 2. Desktop agreed to the change in its `corvid-types` area (effects/cost), on four conditions, answered below.

**What changed.** The compile-time `@budget` bound, and the bound the application contract publishes, used to make a prompt that takes a `PromptImage` unknown, so a budgeted vision agent was never checked at compile time. Now:

- Each call records how many images it sends (`ModelCall::images`, which defaults to 0 in a plan written before it existed).
- The pricer adds each image at the ceiling of each model the call can reach (`Pricing::image_tokens`), at that model's input price.
- `{photo}` in a template counts as `[image]`, the text both engines write in its place. That text is now one constant, `prompt_template::IMAGE_IN_TEXT`, which native code writes too.
- A model with no published ceiling leaves the bound unknown. The reason names the prompt and the model, and says that `image_tokens:` is not built yet.
- A free model needs no ceiling.

**Desktop's conditions.**

1. *One copy of the ceilings.* The table is `corvid_ast::image_token_ceiling`, which the runtime already read. A declared model's ceiling is read by a new `corvid_ast::declared_image_token_ceiling`, which the runtime's routing now calls too. A served contract takes the runtime's own `image_token_ceiling` for each model, so a deployment's catalog is followed.
2. *The bound is sound.* `the_bound_and_the_runtime_count_one_image_alike_on_every_model` declares six models (two Claude tiers, two OpenAI families, an unlisted family and Ollama). For each, it checks that the declarations, a served contract and the runtime give the same ceiling, and that the runtime's estimate for one image equals what the bound counts. Each figure is the most the provider's rule can reach, so a real image never counts more. The runtime's check after each call catches a provider that has since raised its figure.
3. *No default for a model with no ceiling.* There is no default and no guess: the bound stays unknown and names the model. I did not make it a compile error. The proposal decided against that (its "Refuse an image prompt with an unknown ceiling under a `@budget`" alternative), because the run's budget holds such a call against its real cost, and a refusal would break programs that compile today without adding safety. `a_vision_agent_on_a_model_with_no_ceiling_still_compiles` holds this.
4. *Where each ceiling comes from.* The book's budget section (`docs/book/11-prompts.md`, "What an image counts for in a budget") gives the figures, their sources and the date they were read, and points to the one table.

**Found on the way.** An image argument placed in a template also made the text's length unbounded (`placed_bytes` had no answer for it), so the bound was unknown twice over. It now counts the seven bytes of `[image]`. `docs/reference/core-semantics.md` is generated from the guarantee registry, so it was left as it is.

**Alternatives.**
- Counting the ceiling in the prompt's own input tokens: a `route` can reach models with different ceilings, so the pricer, which knows the model, counts it.
- Counting at the provider's largest ceiling when the family is unlisted, as the runtime's estimate does: that is a guess, not a published upper bound, so the bound stays unknown instead.

**Tested (macOS).**
- New: the three driver tests and two `model_call_bounds` tests. Before the change, all of them would have found the bound unknown.
- Also passed: corvid-types lib 814, corvid-abi 148 plus its integration tests, corvid-ast lib 37, corvid-driver lib 378, `contract_cost`, `priced_budget`, `exact_budget`, `budget_across_modules`, `an_image_counts_in_a_route_alike_on_both_engines` and `every_kind_of_prompt_sends_its_image_alike`.
- `cargo check --workspace --all-targets` passed.

**Not tested.** Windows and Linux (CI runs them). No real provider was asked to count an image.

**Changed answers.** A contract that `corvid serve` publishes for a prompt that takes an image now gives a known `bound_usd` where the model has a ceiling. It used to give `null` with `image_input`.

**Still open.** Slice 3, `image_tokens:` on a model declaration, which goes through the one-day wait for a grammar proposal.
