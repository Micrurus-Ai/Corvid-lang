### Model prices MP-4a: the compiler bounds every model call an action makes

The application contract is to publish one upper bound on each action's model cost, for the page and an authorized assistant (frontend review item 18). MP-4a is the compiler half: the token and call bounds, with the price applied by whoever publishes.

**Now:**
- **Each prompt step records its model calls.** Every prompt node of the cost tree carries the calls one run of the prompt makes (`effects::PromptCalls`): which model, an input bound, an output bound, and whether a schema is sent. The model is a named one, the dearest of a `route` or `rollout`, or the deployment's default when the prompt names none.
- **The bounds:**
  - output is `max_tokens`;
  - input is bytes of UTF-8, since every supported tokenizer makes at most one token per byte. That is the fixed text exactly, plus each placed argument at its widest JSON form: a bounded `String` at 6 bytes a character plus quotes, the scalars by their widest values, and an `Option` at the wider of its value and `null`. A fixed framing allowance is added per message and per request.
- **Ensembles, progressive stages, adversarial roles and `escalate_to`** each add their calls.
- **`cost_bound(tree, pricing)`** prices the tree the way `@budget` takes a worst case: a sequence adds, a branch takes its dearer side, a bounded loop multiplies. Prices per million are applied exactly by moving the point six places, as the runtime prices a call.
- **Pricing is a trait** (`effects::Pricing`): a model's price or "bills nothing", the deployment's default model, and a reply schema's tokens. So `corvid serve` can price with the deployment's real prices (MP-4b), and the schema is counted where it is built.

**Unknown, never guessed:**
- **Every gap is a reason** with a kind, a subject (the name, qualified by its module's path when imported) and a sentence. The kinds:
  - `no_max_tokens`;
  - `no_max_length`;
  - `unpriced_model`, never $0;
  - `unbounded_loop`;
  - `unbounded_history`;
  - `image_input`;
  - `tool_results`;
  - `reply_fed_back`;
  - `model_chosen_at_run_time`.
  - `recursion` and `module_not_loaded`: the analysis marks both estimates unbounded but leaves only a zero-cost node in the tree, so a reader of the tree alone would have reported a known, too small bound. They now carry their reason, and `cost_bound` takes the whole estimate, reporting `unbounded` if an estimate with no bound ever yields a known figure.
- **The list** is in tree order, with repeated causes removed.

**Decided:**
- **Repair and judges:** repair (`with repair N`) and the `judged` guard send the model's reply back, and a reply is bounded in tokens but not in bytes, so those prompts are unknown rather than estimated.
- **The reply schema** is counted by the pricer, because `corvid_prompt_format::reply_schema` works on the IR, which the cost analysis runs before.

**Proof:** `crates/corvid-types/src/tests/model_call_bounds.rs`:
- the exact bound of one call;
- a worst case of six calls from a sequence, the dearer branch and a loop of three;
- each reason with its declaration;
- the default model unknown until known, an unpriced model unknown, and a model that bills nothing a known $0;
- a reason listed once however often it is reached;
- a schema's tokens added.

The checker's, driver's and ABI's 898 tests pass.

**Next:** MP-4b publishes the bound in the contract as `capabilities.cost`, with `models` and the deployment's effective prices.
