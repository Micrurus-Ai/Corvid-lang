# A later match arm reads the name an earlier arm's failed guard left

**No longer so, from 2026-12-28.** A later arm does not read an earlier arm's name: a name a pattern binds belongs to its arm, and the later arm binds the value in its own pattern (`Ok(v) -> v + 100`). `E0272` and `E0274` are retired. See [a pattern's name belongs to its arm](2026-12-28-a-patterns-name-belongs-to-its-arm.md). What follows is what was true for two days and was never released.

A `match` arm is tried only when every arm before it failed. An arm can fail two ways: its pattern does not match, and then it binds nothing, since a pattern binds its names only when it matches whole; or its pattern matches and its guard is false, and then the names the pattern bound keep those values. An arm that matched with no guard ran, and no later arm is tried.

So a later arm may read a name an earlier guarded arm hands it:

```corvid
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(v) -> v.length()
        Ok(_) -> v + 100
```

`pick(Ok(3))` is 103 on `corvid run` and in a program built with `corvid build`. The `String` the `Err(v)` arm binds never reaches the last arm, so the checker reads `v` there as the `Int`.

## Still refused

With `E0272`, where the name could hold values of two types:

- a later arm reading a name the guarded arms before it gave two types (`Ok(v) if ...` and `Err(v) if ...`, then `v` in a later arm);
- a later arm reading a name an earlier `match` left with another type than a guarded arm here gives it;
- a read after the `match`, where any arm can have bound the name.

With `E0274`, new, where the name could have no value at all. A name that had no value when the `match` began has one in a later arm only if every value that arm takes passed an earlier pattern that binds it:

```corvid
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        _ -> v + 100
```

```text
[E0274] error: `v` may have no value here: only an earlier arm's pattern gives it one, and this arm can run when that pattern did not match
  help: bind `v` in this arm's own pattern, such as `Ok(v)`, or give it a value before the `match`
```

An `Err` reaches `_` without passing `Ok(v)`. Before, this passed `corvid check`, and `corvid run` stopped with "local binding is unbound" when `r` was an `Err`. Writing `Ok(_) -> v + 100` and `Err(_) -> ...`, or `Err(_) -> ...` before the `_` arm, is allowed: then every value the arm takes passed `Ok(v)`.

A name bound before the `match` always has a value in a later arm: the one from before, until a failed guard gives it the pattern's. A built program now reads it the same way as `corvid run`.

## Not covered yet

- In a built program, a later arm that reads a name an earlier guarded arm took out of a grounded `Option` (`Some(n) if ...` on a `Grounded<Option<Int>>`) is refused by name: native code lets go of that value when the guard fails. `corvid run` runs it.
- In a built program, a later arm that reads a text, list or other value counted by reference that was bound before the `match` and bound again by a guarded arm's pattern (`s = "a"`, then `Ok(s) if ...`, then `_ -> s`) is refused by name. A number works. `corvid run` runs both.
- A name bound inside an `if` and read after it, or bound by only some arms and read after the `match`, can still have no value; the checker does not refuse those yet.
