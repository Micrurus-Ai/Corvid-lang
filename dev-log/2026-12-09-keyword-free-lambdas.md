### A lambda is written without a keyword (pure functions as a headline, Phase 1, slice 2)

**What ships.** `x -> x + 1`, `(a, b) -> a + b`, `() -> 42` and `(n: Int) -> n + 1` are lambdas. A lambda is still one expression, still pure, still captures by value; only the spelling changed. `fn (x) -> ...` compiles in this release with the warning `W0212` at its keyword. Design and alternatives: [the phase proposal](../docs/proposals/calc-and-lambdas.md).

**Where an arrow already meant something, it still does.** Three places put `->` after an expression before this change:

- a `match` arm's guard: in `Low if ready -> 1` the arrow ends the guard, as it always did, and `ready -> 1` is not a lambda;
- a prompt route's guard: in `route:` the line `urgent -> fast_model` is the guard `urgent` and the model `fast_model`. The phase proposal listed two places and missed this one, because the grammar reference writes a route arm without the word `expr`; an existing checker test caught it (`route_guard_not_bool_is_rejected`), and the proposal is corrected in its own pull request;
- `try ... else failure -> value`: the name and the arrow bind the failure, as they always did.

A lambda as an arm's result or as the `else` value would read two ways (`Low -> x -> x + 1`), so it must be parenthesised, and writing it bare is an error that says "parentheses around the lambda: `(x -> ...)`". Inside any brackets (a call's arguments, a list, parentheses) a lambda is free: `Low if xs.any(x -> x > 2) -> 1` needs nothing extra.

**How.** The parser keeps what an arrow means at the top level of the expression it is reading (`LambdaStop`), sets it for a guard, an arm's result and an `else` value, and puts it aside at every opening bracket and back at the closing one, in the one function that consumes a token. So the rule needs no list of the places brackets occur. A parenthesised list is a lambda's parameters only when every item is a name optionally followed by `: Type` and an arrow follows the `)`; `(a + b)` stays an expression. Nothing after the parser changes: both spellings build the same node, with the old one marked for the warning.

**Three tiers.** The browser tier parses the same grammar, so views take the new lambda with no separate work. No behaviour changes on any tier.

**Proof.** `crates/corvid-driver/tests/keyword_free_lambdas.rs`: every form against its `fn` form; capture, generic annotations and a lambda whose body is a lambda; guards with a name, a parenthesised name and a comparison keep their meaning; a lambda in a guard and as an arm's result in parentheses; the two errors; the warning, once per old lambda at its keyword. The syntax suite (271) holds every existing use of `->`, and the grammar drift test has evidence for both spellings.

**Not in this slice.** `corvid fmt`'s rewrite (slice 3) and converting the repository's lambdas (slice 4).

**Not checked.** Native code: a lambda reaches code generation as the same node whichever way it is written, and no native test was added. The result of a `replay ... when pattern -> expr` arm was not given the parenthesis rule and was not tested with a lambda.
