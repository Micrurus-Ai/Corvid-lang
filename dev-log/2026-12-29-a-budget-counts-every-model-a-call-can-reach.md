# A budget counts every model a call can reach

Follows the entry on a model's own token limit. Three things made the published bound wrong or its reason untrue: `fall_back_to` (1901), a price declared in an imported module (1903), and `adversarial` (1905).

**What a move can cost,** run on both engines with the stand-in model, which can now be told which models fail (`CORVID_TEST_MOCK_LLM_FAILS`):

| Question | Answer |
| --- | --- |
| Is the failed call charged? | No, on either engine. |
| How many moves? | One for each model in the entry's list, in order, each tried once. A fallback's own list is not followed. |
| What is charged? | The answer, once, at the price of the model that gave it, with the limit the request first carried. |
| Did the run's budget hold it? | In a built program, yes. On the interpreter, no: it charged the budget at the price of the model that failed. Fixed. |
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

RESULTS
