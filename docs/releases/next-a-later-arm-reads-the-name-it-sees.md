# A later match arm reads the name an earlier arm's failed guard left

This page is the record the next release's notes copy under "what is new", "what stopped compiling" and "what to change". It is not a release's notes by itself.

## What is new

A `match` arm may read a name that an earlier arm's pattern bound before that arm's guard failed, when the earlier arms that can hand it on give it one type. This now compiles, and `corvid build` runs it too:

```corvid
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> v.length()
        Ok(_) -> v + 100
```

The last arm is tried only when `r` is an `Ok` whose value is 10 or less, so `v` is the `Int` the guarded arm bound. Before, `E0272` refused it, because the unguarded `Err(v)` binds a `String`, though an arm that matched with no guard runs and no later arm is tried. Where the arms that can hand a name on give it two types, the read is still refused with `E0272`, and so is a read after the `match` whose arms gave it two types.

## What stopped compiling

A `match` arm that reads a name only an earlier arm's pattern gives a value, where a value can reach the arm without that pattern matching, is refused with `E0274`:

```corvid
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        _ -> v + 100
```

```text
[E0274] error: `v` may have no value here: only an earlier arm's pattern gives it one, and this arm can run when that pattern did not match
```

Before, this compiled, and with `r` an `Err`, `corvid run` stopped with "local binding is unbound"; `corvid build` failed with "no variable for local". The rule from [what may change](../stability.md), "New refusals", applies: the program fails on a path the compiler can see. The fix is to bind the name in the arm's own pattern (`Ok(v) -> v + 100`), to give the arm a pattern every value of which passed the earlier one (`Ok(_)`, with an `Err(_)` arm), or to give the name a value before the `match`.

| | Before | Now |
| --- | --- | --- |
| a later arm reads a name only a guarded earlier arm binds, and every value it takes passed that arm's pattern (`Ok(_) -> v` after `Ok(v) if ...`) | compiled; a build failed | compiles and builds |
| the same, where an unguarded arm binds the name with another type (`Err(v) -> ...` between them) | refused, `E0272` | compiles and builds |
| a later arm reads a name an earlier arm binds, and some value reaches it without passing that pattern (`_ -> v` after `Ok(v) if ...`, or `Err(e) -> v` after `Ok(v) -> ...`) | compiled; failed when it ran that way | refused, `E0274` |
| guarded arms give the name two types, read in a later arm | refused, `E0272` | refused, `E0272` |

## What to change

This changes what a built program does. Before, a program built with `corvid build` that read such a name in a later arm either failed to build ("no variable for local ... compiler bug"), or, for a name bound before the `match`, read the value from before the `match` where `corvid run` read the one the failed guard left:

```corvid
agent pick(r: Result<Int, Int>) -> Int:
    n = 7
    return match r:
        Ok(n) if n > 10 -> 1
        _ -> n
```

With `r` set to `Ok(3)`, `corvid run` returned 3 and the built program returned 7. Both now return 3. Nothing to change in source: the built program now gives the answer `corvid run` always gave. Where that name holds a text, list or other value counted by reference, `corvid build` now refuses the later arm's read by name instead of reading the value from before the `match`; give the pattern's value its own name, or run on the interpreter.

## What did not change

`corvid run`, `corvid serve` and `corvid test` run every such program that still compiles as before. A built program reading a name inside the arm whose pattern binds it is unchanged.
