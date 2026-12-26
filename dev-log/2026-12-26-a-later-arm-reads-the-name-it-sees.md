# A later match arm reads the name an earlier arm's failed guard left

Market-readiness item 527, found with item 483 (#1368).

## What was wrong

`E0272` refused a read of a name in a later `match` arm whenever the earlier arms bound it with different types. Only an earlier arm whose guard failed can hand a later arm its binding: a pattern binds its names only when it matches whole (the interpreter collects them and applies them on success), and an arm that matched with no guard ran, so no later arm is tried. So this correct program was refused:

```corvid
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> v.length()
        Ok(_) -> v + 100
```

Probing the area turned up two more faults, fixed here because the fix for 527 cannot be right without them:

- **Native code gave each arm only the names from before the `match`.** A later arm reading a name a failed guard left (`Ok(v) if v > 10 -> 1`, then `Ok(_) -> v + 100`, which the checker already allowed) failed to build with "no variable for local `v` — compiler bug". With a name bound before the `match` (`n = 7`, then `Ok(n) if n > 10 -> 1`, `_ -> n`), the built program read 7 where `corvid run` read the failed guard's value.
- **A later arm could read a name no arm on its way bound.** `Ok(v) if v > 10 -> 1`, then `_ -> v + 100`, passed `corvid check`; with `r` an `Err`, `corvid run` stopped with "local binding #1 is unbound". `Ok(v) -> 1`, then `Err(e) -> v`, the same. Once native code hands a failed guard's value on, such a read would have read a zero there instead of failing, so this had to be refused before native code could hand anything on.

## What changed

- **Checker** (`checker/branch_bindings.rs`, `checker/match_check.rs`). Each open `match` keeps, beside every type its arms gave a name (what a read after the `match` may find), the types a later arm may find: those the patterns of guarded arms gave it, and any an earlier `match` left in it. A later arm is refused with `E0272` only where those differ, and reads the name as that one type, not as the last arm's.
- **New `E0274`.** A name that had no value when the `match` began has one in a later arm only if every value that arm's pattern takes, and no earlier unguarded arm takes, is taken by an earlier pattern that binds it. `checker/match_coverage.rs` gains `rows_take_every_value_of`, the usefulness walk on the same pattern matrix that exhaustiveness uses. The walk of the names a pattern binds is the one `effects/grounded.rs` already had, now shared.
- **Native code** (`lowering/expr/match_value.rs`). Each name a guarded arm's pattern binds gets one variable for the later arms, given the pattern's value on each failed guard; a name bound before the `match` starts with its value from before. A guarded arm whose pattern made a value (a payload of a grounded `Option`) releases it when the guard fails, so its names are not handed on, and a later arm reading one is refused by name.

## Decisions

- **Count only arms that can hand the name on, rather than drop the rule for later arms.** Dropping it would let a later arm read a name guarded arms gave two types.
- **Refuse a read that may find no value, rather than leave it to the run.** The interpreter already stopped there; native code would have read a zero. The proof is pattern coverage, which the checker already has, so the rule is exact for patterns: `Ok(_) -> v` after `Ok(v) if ...` is allowed, `_ -> v` is allowed only when an `Err(_)` arm comes first.
- **One variable per handed-on name, assigned on each failed guard,** rather than reusing each arm's own variable: with two guarded arms binding one name, a run that passed the first arm's failed guard and missed the second's pattern must still read the first arm's value.
- **What stays out:** a name bound inside an `if` and read after it, or bound by some arms only and read after the `match`, can still have no value; the checker does not refuse those. That is wider than this item (it needs a rule for every block) and is reported for the list.

## Tested

(filled in below)

## Not tested

(filled in below)
