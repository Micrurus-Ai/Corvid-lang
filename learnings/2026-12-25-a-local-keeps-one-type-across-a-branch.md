# A name keeps one type inside a branch or a loop

**Changed on 2026-12-28.** What this entry says about a name a `match` pattern binds is no longer so: such a name belongs to its arm and is not read after the `match`. See [a pattern's name belongs to its arm](2026-12-28-a-patterns-name-belongs-to-its-arm.md). The rest stands.

A name lives for the whole body: `word = ...` inside an `if` binds the same `word` as the line before it. So inside an `if`, an `else`, a `for` or `while` body, or a match arm, a name that held a value before the block can only be given a value of the same type. Giving it another type is refused with `E0271`:

```corvid
agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        word = "a" + "b"
    return word
```

```text
[E0271] error: `word` holds `Int`, and inside this `if` it would hold `String`
```

With `flag` false, `word` would still hold the `Int` 1, returned from an agent that promises a `String`. Before this, the program compiled and did exactly that. In a loop, the code before the new binding runs again on the next pass and would find the new value. A name first bound inside the block may take another type in that block's own straight-line code, as at the top level; only a read after a loop whose `break` or `continue` came between its two bindings is refused (`E0273`), since that path left the old value.

The fix is a new name for the new value:

```corvid
agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        text = "a" + "b"
        return text
    return "none"
```

Still allowed:

- straight-line code giving a name another type: `text = raw`, then `size = text.length()` or `text = text.length()`;
- a name first bound inside a block taking another type in that block: `piece = n`, then `piece = piece.to_string() + "!"` inside a `for` body;
- the same type in each branch, read after them: `if flag: result = "yes" else: result = "no"`, then `return result`;
- a list that starts as `[]` and grows in a loop: `kept = kept + [item]`.

A match pattern that binds a name from before the `match` binds it the same way, and is held to the same rule. A name that is new to the `match` belongs to its arms: each arm has its own, so `Ok(v) -> v.length()` beside `Err(v) -> v` is fine with two different types. Only reading that `v` after the `match` is refused (`E0272`), since it could hold either; use it inside the arms, or name each for what it holds, `Ok(count)` and `Err(reason)`.

The rule and the alternatives considered: [the proposal](../docs/proposals/a-local-keeps-one-type-across-a-branch.md).
