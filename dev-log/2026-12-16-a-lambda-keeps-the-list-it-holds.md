# A lambda keeps the list it holds

2026-12-16. Found while preparing lambdas of any type for native code (part of #690).

## What was wrong

A built binary stopped with "corvid_release on already-freed allocation" when a lambda held a list and passed it to an agent in its body:

```corvid
agent pick(n: Int, xs: List<Int>) -> Int:
    return xs[0] + n

agent main() -> Int:
    xs = [10, 20]
    out = [1, 2, 3].map(fn (n) -> pick(n, xs))
    return out[0] + out[1] + out[2] + xs.length()
```

The interpreter answers 38. Two mistakes met:

1. **In the body.** The ownership pass walks an agent's statements and does not walk a lambda's body, which is compiled as a function of its own. So a read in the body has no reference set aside for it. The agent call in the body passed the lambda's own reference to the list, and the agent, which ends every parameter itself, released it. The second call read a freed list.
2. **Where the lambda is made.** The analysis read the body's uses as if they happened there: the list "passed to an agent" was counted as handed over at the point the lambda was made, so a reference was set aside that nothing ever took. Alone, that is a leak of one.

## What changed

- A lambda's body is lowered the way a `match` arm's operands are: each read of a held value takes a reference of its own (`in_match_operand`, in `lowering/expr/callback.rs`).
- Where a lambda is made, every read in its body is borrowed (`dataflow/cfg.rs`): making a lambda only reads what it holds and takes its own reference for each.

## What was tested and what was not

- `a_lambda_that_passes_a_held_list_to_an_agent_keeps_it` and `a_lambda_called_twice_by_name_keeps_the_list_it_holds` in `crates/corvid-codegen-cl/tests/parity/list.rs`, on both tiers with the allocation count. The first failed before the fix with the double release, and after the first half of the fix with a leak of one, which is how the second mistake was found.
- Both pass with `CORVID_DUP_DROP_PASS=0`, run by hand, with the existing lambda tests.
- Not tested: a lambda whose lifted body fails part way with a held list passed on. The failure tests that exist hold no list.

## What this means for the next slice

A lambda's body is the one place native code lowers an expression the ownership pass never saw. The next slice (lambdas of any type) lifts a lambda's body into a function the compiler makes, so the pass sees it like any other; this fix is what holds until then, and stays correct for the integer lambdas that are not lifted.
