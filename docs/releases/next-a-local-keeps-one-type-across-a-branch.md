# A name keeps one type inside a branch or a loop

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What changed

Inside an `if`, an `else`, a `for` or `while` body, or a match arm, a name that held a value before the block was entered can now only be given a value of the same type. Giving it another type is refused with `E0271`. A name first bound inside the block may still take another type in that block's own straight-line code, as at the top level. A `break` or `continue` between such a name's two bindings in a loop body leaves the earlier value after the loop, so reading the name after the loop is refused with `E0273` until it is bound again. A name a match pattern binds that held nothing before the `match` belongs to the arms and is not compared across them; reading it after the `match` where its arms gave it different types is refused with `E0272`:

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

Before, this compiled, and with `flag` false `corvid run` returned the `Int` 1 from an agent declared to return a `String`. A build refused it in other words.

| | Before | Now |
| --- | --- | --- |
| a name given another type inside an `if`, `else` or nested `if` | compiled; the value after it could be the earlier type | refused, `E0271` |
| a name bound before a loop, given another type in its body | compiled; a read earlier in the body found the new value on the next pass | refused, `E0271` |
| a name first bound in a loop body, given another type after a `break` or `continue`, and read after the loop | compiled; the `break` or `continue` left the earlier value after the loop | refused, `E0273` |
| a name first bound inside a block and given another type later in that block (`piece = n`, then `piece = piece.to_string()`) | compiled | compiles |
| a match arm's pattern binding a name from before the `match` to another type | compiled | refused, `E0271` |
| two arms of one `match` binding one new name to two types (`Ok(v) -> v.length()`, `Err(v) -> v`), each read in its own arm | compiled | compiles: each arm has its own `v` |
| that name read after the `match` (`return v`) | compiled; it read the last arm's type whichever arm ran | refused, `E0272` |
| the same type in a branch, a loop or an arm | compiled | compiles |
| a list written `[]` that grows in a loop (`kept = kept + [item]`) | compiled | compiles |
| straight-line code giving a name another type (`text = raw`, then `text = text.length()`) | compiled | compiles |

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals": each refused program could return, pass or compare a value as a type it was not, which is a mistake the compiler should always have caught, so there is no warning period.

Some refused programs ran correctly: a branch that gives a name a new type and then returns at once. The checker cannot tell them from the wrong ones, and the stability page's "a program that was correct is unaffected" does not hold for them. Each is fixed by renaming one value, which the error says.

## Who is affected

A program that gives a name it bound before an `if`, `else`, loop body or match arm a value of another type inside it (a match pattern rebinding a name that held a value before the `match`), or that reads a name after a `match` whose arms gave it two types, or after a loop whose `break` or `continue` left it with another type. None of this repository's examples, corpus programs or `std` modules does.

## What to do

Give the new value a new name:

```corvid
agent pick(flag: Bool) -> String:
    word = 1
    if flag:
        text = "a" + "b"
        return text
    return "none"
```

After a `match` whose arms bind one name to two types, use the name only inside the arms, or name each for what it holds: `Ok(count) -> ...`, `Err(reason) -> ...`.
