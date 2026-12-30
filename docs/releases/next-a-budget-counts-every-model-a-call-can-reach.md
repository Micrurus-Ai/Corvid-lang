# A budget counts every model a call can reach

This page is the record the next release's notes copy under its own heading, because a budget that was always too small can now stop a program compiling. It is not a release's notes by itself.

## What changed

**Fallbacks and configured prices.** `fall_back_to` in `corvid.toml` moves a failed call to another model, which may charge more. The compile-time `@budget` check and the contract's `bound_usd` did not count it. Now each call is counted at the dearest model it can reach. The compile-time check also uses the prices the project's `corvid.toml` gives, which replace the declared ones when the program runs.

**On the interpreter, a moved call is charged at the model that answered.** The interpreter charged a moved call to its `@budget` at the price of the model that failed. A built program already charged the model that answered. Both now stop at the same amount.

**Imported models.** A model declared in an imported module has its price in the bound. It was said to have none.

**`adversarial` checks.** The bound is the sum of the three stage prompts. It was always unknown, with a reason that called each stage prompt a model with no price.

**`escalate_to`.** A weak streamed answer is sent back to the stronger model as text, whose length nothing bounds. The bound left that text out. It is now unknown, with the reason `reply_fed_back`.

**The contract.** An entry in `models` gains `fall_back_to` when a failed call to that model moves. The models it moves to are listed too, and so are the models imported modules declare. A build prices the contract file it writes with the project's `corvid.toml`. `corvid serve` and a built server price theirs again when they start, with the file they run with.

## Who is affected

- A budgeted agent whose budget is below what a fallback, a configured price, an imported model or an `adversarial` check's stages can cost no longer compiles. The error gives the worst case and says it was worked out with `corvid.toml`.
- A run on the interpreter that moved to a dearer model may now stop at its budget, as a built program does.
- A run under a budget is refused before its call is sent when a model the call can move to is billed per token and has no price.

## What to do

Raise the `@budget`, lower `max_tokens`, choose a cheaper fallback, or give the named model its price.
