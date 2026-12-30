# A budget counts a model's own token limit

Readiness 762. A model declared with `max_tokens: 200` sends that limit on every call whose prompt sets none, but the compile-time `@budget` bound counted only a prompt's `with max_tokens`. An author who had bounded every answer was told by `W0252` that the budget could not be checked.

**What a request carries,** measured on the interpreter and from a built program with the stand-in model, which now writes a request's `max_tokens` when it has one. Both engines agree on every row.

| Case | `max_tokens` sent |
| --- | --- |
| The prompt sets it, the model does not | the prompt's |
| Only the model sets it | the model's |
| Both, the prompt's smaller or larger | the prompt's |
| Neither | none |
| A prompt that names no model, on a default model that declares a limit | none, unless the prompt sets one |
| `route`, `rollout` | the limit of the model chosen |
| `ensemble`, `progressive` | each model's own |
| `adversarial` | each stage prompt's, by the same rule |
| A model declared in an imported module | that model's |
| A streamed prompt | as an ordinary one |
| A streamed answer handed on by `escalate_to` | the stronger model's |
| Each turn of a function-calling prompt | the same on every turn |
| `with repair` | the first request's, on every retry |

A call that `corvid.toml` moves to another model after a failure (`fall_back_to`) keeps the first request's limit; that was read in the code, not run.

**One rule.** `corvid_ast::call_token_limit(prompt, model)` says which limit a call carries. `IrPrompt::sampling` calls it, and the interpreter, native code and every strategy go through that; the bound (`effects/cost/model_calls.rs`) calls it too. A model's declared limit is read by one function (`declared_max_tokens`) in lowering and in the bound. The compile-time check, the contract a build writes and the contract both servers publish all price the same plan.

**The bound.** A call that goes to one of several models was priced at one output limit. It is now priced at each model's own limit and price, and the dearest is taken. Taking the largest limit at the dearest price would also have been sound, but would refuse budgets no call can pass: a cheap model with 5,000 tokens beside a dear one with 100. A model with no limit leaves the bound unknown, and the reason names that model.

**Found and fixed on the way.**
- The interpreter's `with repair` retry of a prompt that names no model read the default model's `max_tokens`, `temperature` and `top_p`, which its first request and native code did not. It now repeats the first request's.
- A prompt with only `output_format:` runs on the cheapest model that gives the format, but a served contract priced it at the deployment's default model, a bound that could be too small. It is now unknown, as `requires:` already was.

**Why a budget may now be refused.** A budget below the worst case its models allow was always too small; it is now an error, not a warning. This is a new refusal under `docs/stability.md`, in the release note. No program in `examples/`, `tests/corpus`, the tours or the book declares a model with `max_tokens` under a budget, so none is newly refused.

**Weak, and not changed here.** What a call moved by `fall_back_to` costs is not in the bound, a model declared in an imported module has a limit but no price in it, and an adversarial check's bound does not follow its three stages. Each is reported for the readiness list.

**Tested (Linux, under WSL).** Against the old behaviour first: 5 of the new bound tests, all 4 of `a_budget_counts_a_models_own_token_limit` and `a_request_carries_the_limit_its_budget_counts` fail, and pass after. `a_request_carries_the_limit_its_budget_counts` runs one program on the interpreter and as a built binary, compares every request's limit with the table above, and holds each to the limit the program's cost plan counts. `both_servers_serve_the_same_contract_priced_as_they_charge` now has a prompt bounded only by its model and one with an unbounded candidate. `corvid check` over the 204 programs in `examples/` and `tests/corpus` says the same as before, and the 45 tours load as before (a tour prints no warning): none declares a model's `max_tokens`, so the 14 examples that warn still do and nothing is newly refused.

**Not tested.** Windows and macOS (CI runs them). No real provider was called.
