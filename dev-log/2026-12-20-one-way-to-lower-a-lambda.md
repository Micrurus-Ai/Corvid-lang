# One way to lower a lambda

**What.** Native code had two ways to lower a lambda's body in the lambda's own function. One was the call lifting leaves: the body moved into an agent, called with the names it reads. The other was a separate list of what a lambda over numbers could hold: number literals, names, indexing and length of a list of numbers, arithmetic, and calls. That list (`native_lambda_locals`'s second half) is retired. Every lambda native code lowers is now lifted into an agent, and its work is lowered as any function's is. So nothing has to be decided twice about what a lambda may contain.

**Done first, so the list methods lose nothing.** A list method writes the lambda passed to it into its own loop (`list_transform_loop`). Until now, a lambda whose body was more than number arithmetic, over text for example, was lifted on its own before the list method saw it. The loop then held a call of the lifted agent and made one call per item, the call that writing the lambda in exists to remove. Now `outage_lift` does not lift a lambda that a list method writes into its loop. Its body is visited where it lands, in the loop, as any agent's body is. A lambda whose failure must be checked is still lifted first, as before.

**Measured.** 2026-12-20, Apple M3, release builds, ten runs each, wall-clock. Each pair of builds gives the same answer.

| Program | Before | After |
| --- | --- | --- |
| 300 rounds of `map`, `filter` and `fold` with text lambdas over 20,000 words | 0.69 s (0.68–0.71) | 0.67 s (0.67–0.68) |
| 20,000,000 calls of a number lambda passed to an agent and called there by name | 0.63 s (0.63–0.65) | 0.645 s (0.64–0.65) |

The second row is the cost: a number lambda called by name now makes one more call, to its agent, under a nanosecond each. It is kept, because one rule for every lambda body is worth more than that, and a lambda passed to a list method, the common case, is written into the loop and makes no call at all.

**Kept.** The guard in `lowering/expr/callback.rs`, under which a lifted lambda runs nothing while a failure is held, stays. Its comment said a native list method called the lambda for each item, which is no longer true. What it guards now is a library build: a failure in an expression is held until the statement's test, and the expression runs on to it. The comment says so.

**Also.** The both-servers form test from #1057 left a warning ("field `2` is never read"): it keeps its temporary folder only so the folder outlives the server. The field is now marked and explained.

**Tested.**
- All of `corvid-codegen-cl`, including the 395 parity tests. Each runs on the interpreter and as a built binary, most with the leak check, among them every lambda test in `parity/function_values.rs` and the failing-lambda tests in `parity/outages.rs`.
- All of `corvid-driver`, `corvid-cli` `list_methods_write_into_their_own_copy`, and `cargo check --workspace --all-targets` with no warnings.

**Not tested.** Linux and x86-64 were not measured.

**Still open.** A lambda bound to a name with no type written (`loud = text -> text + mark`) is refused in native code, saying to write the type. The roadmap item stays open for it.
