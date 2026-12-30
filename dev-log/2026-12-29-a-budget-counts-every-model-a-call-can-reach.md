# A budget counts every model a call can reach

Follows the entry on a model's own token limit. Three things made the published bound wrong or its reason untrue: `fall_back_to` (1901), a price declared in an imported module (1903), and `adversarial` (1905).

**What a move can cost,** run on both engines with the stand-in model, which can now be told which models fail (`CORVID_TEST_MOCK_LLM_FAILS`):

| Question | Answer |
| --- | --- |
| Is the failed call charged? | No, on either engine. |
| How many moves? | One for each model in the entry's list, in order, each tried once. A fallback's own list is not followed. |
| What is charged? | The answer, once, at the price of the model that gave it, with the limit the request first carried. |
| Did the run's budget hold it? | In a built program, yes. On the interpreter, no: it charged the budget at the price of the model that failed, so under `@budget($0.0149)` a run whose trace records $0.015 finished with exit 0. The same charge is in the source of every release back to 0.1.0 (read, not run). Fixed. |
| A streamed or a `with batch` call? | It does not move. |

So a call costs at most the dearest model it can reach: a maximum, not a sum. What a provider itself bills for a call that failed is not known to Corvid and is not counted.

**One rule.** `ModelCatalog::fallbacks_of` says where a failed call goes. The call, its price check and the bound ask it. `ModelCatalog::price_contract` puts a `corvid.toml`'s prices and fallbacks into a bound's pricing, and is called by the compiler for the project's file and by `Runtime::price_contract` for a server's. `program_models` is the one lookup of a declared model across a program; the bound reads a model's limit and its price by it.

**A deployment with another file.** The compiler can only see the project's file. The error says so. A running server knows its own file, so it prices the contract again when it starts. That was already done for prices; the plan it prices from now holds the source's prices alone, so nothing the build machine's file said is left in a deployment whose file does not say it. A server does not refuse to start when its own bound is over a `@budget`: the budget still holds each run, and a deployment that changes a price should not stop a server that would stay within its budget on every ordinary call.

**A file that cannot be read** leaves the bound unknown and is named in `W0252`, since no run starts with it.

**Also found and fixed.**
- `escalate_to` sends the weak answer back as text; the bound counted the stronger call without it.
- Under a budget, a fallback billed per token with no price was charged nothing. The call is now refused before it is sent, as an unpriced model is.
- A durable job that resumed charged a saved answer at the first model's price. The journal keeps the model that answered.
- An ensemble's disagreement call on the interpreter did not check that its model has a price under a budget. Native code did.
- Two modules' prompts of one name shared one reply-schema size in the bound; the larger is used.

**Alternatives.** Adding the failed calls to the bound (they are not charged). A sum over the list (at most one answer). Reading `CORVID_CONFIG` while compiling (the same source would compile or not by the environment). A streamed prompt counted without its fallbacks: whether a prompt streams is decided after the bound is made, so it is counted as if it moves, which can only over-count.

**Not changed here.** When a provider reports no usage, a call is charged by its reply's bytes, which can pass the tokens its `max_tokens` allows (1907).

**Tested (Linux, under WSL).** On the code before this change, `a_call_that_moves_is_charged_at_the_model_that_answers` fails: the interpreter finishes a run its budget should stop, and the built program stops. After it, both stop, and both finish at exactly $0.015. New tests: that one (2, both engines); `a_budget_counts_every_model_a_call_can_reach` (7, compile time and the contract a build writes); five bound tests in `model_call_bounds`; an unpriced fallback refused under a budget; a saved turn keeping the model that answered. `both_servers_serve_the_same_contract_priced_as_they_charge` now also runs each server with another deployment's file. `a_request_carries_the_limit_its_budget_counts` now holds an adversarial check's three stages to the bound too.

`corvid check` over the 274 programs in `examples/`, `tests/corpus` and `benches/`, and the 45 tours, says the same with the compiler from before this change and after it: nothing is newly refused.

**Not tested.** Windows and macOS (CI runs them). No real provider was called, and no older release was run. The compile-time tests were not run against the old compiler.
