# 2026-12-01: the contract's cost bound uses batch prices

**What shipped.** The bound an action publishes in its contract (model prices MP-4b) priced a `with batch` prompt at the ordinary prices, while the runtime charges it the batch prices. Now:
- each estimated model call knows whether it goes through a batch (`ModelCall::batch`);
- `Pricing` gains `batch_price`, which by default is the ordinary price, so a pricer without batch prices can only over-count;
- the contract's pricing returns the declared batch input and output prices, still taking the dearest of the batch input and the cache prices for an input token;
- the prices come from the declaration or, in `corvid serve`, from `corvid.toml`.

**Why.** A page or an assistant that reads the bound before starting an overnight action should see what it will really cost. One formula prices the bound and the run.

**Contract shape.** Unchanged. Only the bound's value moves, so frontend's parsing is untouched.

**Tests.** `crates/corvid-driver/tests/contract_cost.rs` `a_batch_prompts_bound_is_at_the_batch_prices`: on a model whose batch prices are half its ordinary ones, the batch prompt's bound is exactly half.
