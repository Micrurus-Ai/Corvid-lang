# A name has a value before it is read

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What changed

A name can now be read only where every path that reaches the read gave it a value. A name bound in only one side of an `if`, only inside a loop body, or only on some paths to a `break` out of a `while true` loop, and read after, is refused with `E0275`:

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

Before, this compiled. With `flag` false, `corvid run` stopped at `return x` with "local binding #1 is unbound". A build refused some of these shapes as a compiler bug ("no variable for local") and compiled others into a binary that read a value nobody gave: a `for` loop's name read after a loop that ran zero times gave `0`.

| | Before | Now |
| --- | --- | --- |
| a name bound only inside an `if` with no `else`, read after it | compiled; stopped at the read when the condition was false | refused, `E0275` |
| a name bound in one side of an `if ... else`, read after it | compiled; stopped at the read on the other side | refused, `E0275` |
| a name only some arms of a `match` bind (`Ok(v) -> ...`, `Err(_) -> ...`), read after the `match` | compiled; `corvid run` and `corvid build` failed with a compiler bug | refused, `E0346`: see [a pattern's name belongs to its arm](next-a-patterns-name-belongs-to-its-arm.md) |
| a name bound in a `for` or `while` body, or the loop variable, read after the loop | compiled; stopped at the read, or a built binary read `0`, when the loop ran zero times | refused, `E0275` |
| a name bound in a `while true` loop only after a `break` that can leave first | compiled | refused, `E0275` |
| a name read with `x += 1` or a record's shorthand field (`Point { x }`) in any of these places | compiled | refused, `E0275` |
| a name both sides of an `if ... else` bind | compiled | compiles |
| a name bound in one side where the other side ends with `return`, `break` or `continue` | compiled | compiles |
| a name bound before the `if` or loop and bound again inside it | compiled | compiles |
| a parameter bound again inside an `if` | compiled | compiles |

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals": each refused program can stop on some input with an error about the interpreter's own numbering, or give a wrong answer from a build, which is a mistake the compiler should always have caught, so there is no warning period.

Some refused programs never take the path with no value (a flag that is true in every real run). The checker cannot tell them from the others, so the stability page's "a program that was correct is unaffected" does not hold for them. Each is fixed by one line, which the error says.

## Who is affected

A program that binds a name inside an `if` or a loop body and reads it after, where some path to the read does not bind it. None of this repository's examples, corpus programs or `std` modules does.

## What to do

Give the name a value before the branch, the value it should have when the branch does not run:

```corvid
agent pick(flag: Bool) -> Int:
    x = 0
    if flag:
        x = 7
    return x
```

Or give it a value on every path (an `else` that binds it too), or end the path that does not with `return`.
