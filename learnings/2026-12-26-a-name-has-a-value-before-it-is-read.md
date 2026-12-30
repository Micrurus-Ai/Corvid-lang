# A name has a value before it is read

**Changed on 2026-12-28.** What this entry says about a name a `match` pattern binds is no longer so: such a name belongs to its arm and is not read after the `match`. See [a pattern's name belongs to its arm](2026-12-28-a-patterns-name-belongs-to-its-arm.md). The rest stands.

A name lives for the whole body, so `x = 7` inside an `if` binds the same `x` a later line reads. A read is accepted only where every path that reaches it gave the name a value. Otherwise it is refused with `E0275`, which names the variable, points at the read and says which path leaves it empty:

```corvid
agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    return x
```

```text
[E0275] error: `x` may have no value here: the `if` above gives it one only when its condition is true
  Help: give `x` a value before the `if`, such as `x = ...` with the value it should have otherwise, so every path to this line gives it one
```

Before, this compiled: with `flag` false, `corvid run` stopped at the read, and a built program could read a value nobody gave.

The same holds for a name bound in one side of an `if ... else`, in only some arms of a `match` (`Ok(v) -> 1`, `Err(_) -> 0`, then `return v`), in a `for` or `while` body or as the loop variable (a loop may run zero times), and in a `while true` loop only after a `break` that can leave first. A read with `x += 1` or a record's shorthand field (`Point { x }`) counts as a read.

Still allowed:

- a name every path binds: both sides of the `if ... else`, or every arm of the `match`;
- a name one side binds where the other side ends with `return`, `break` or `continue`: nothing after it runs on that path;
- a name bound earlier in a loop body, read later in the same body;
- a name bound before the branch, or a parameter, bound again inside it;
- in a `while true` loop, a name bound before every `break`.

The fix is a value before the branch, the one the name should have when the branch does not run (`x = 0`, then `if flag: x = 7`), or a binding on every path.

In the REPL the rule applies inside each turn. Across turns, only a name that holds a value is kept, so after `if flag: y = 1` with `flag` false, a later turn reading `y` is told it is not declared.

The rule, how each construct is treated and the alternatives considered: [the proposal](../docs/proposals/a-name-has-a-value-before-it-is-read.md).
