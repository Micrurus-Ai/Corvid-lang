# A pattern's name belongs to its arm

This page is the record the next release's notes copy under "What stopped compiling" and "What was fixed". It is not a release's notes by itself.

It replaces the record "A later match arm reads the name an earlier arm's failed guard left", which described two days of unreleased behaviour and is removed.

## What changed

A name a `match` pattern binds now belongs to its arm. The arm's guard and its result read it, and it ends with the arm. Two arms may bind one name, each its own, of its own type:

```corvid
agent size(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> v * 2
        Ok(v) -> v + 100
        Err(v) -> v.length()
```

Before, a pattern's name was a name of the whole body, and could be read after the `match` and in later arms.

## What stopped compiling

**A pattern's name read outside its arm**, after the `match` or in another arm, is refused with `E0346`:

```corvid
agent main() -> Int:
    r: Result<Int, Int> = Ok(4)
    match r:
        Ok(v) -> v
        Err(v) -> v
    return v + 1
```

```text
[E0346] error: `v` is read outside the match arm that binds it: the pattern on line 5 gives `v` a value for its own arm only, so here it holds nothing
  Help: give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`
```

**A pattern that binds a name already in use** where the `match` is written (a name of the body, a parameter, a loop variable, a lambda's parameter, a name an enclosing arm's pattern binds) or binds one name twice is refused with `E0347`:

```corvid
agent main() -> Int:
    r: Result<Int, Int> = Ok(4)
    v = 100
    match r:
        Ok(v) -> v
        Err(_) -> 0
    return v + 1
```

```text
[E0347] error: this pattern binds `v`, and `v` already has a value here, given on line 3. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use
  Help: give the pattern another name, and read that name inside the arm: for example `inner_v`
```

| | Before | Now |
| --- | --- | --- |
| a pattern's name read after the `match`, every arm binding it with one type | `corvid run` ran it; `corvid build` failed with "no variable for local ... compiler bug" | refused, `E0346` |
| the same, where the arms gave it two types, or only some arms bound it | refused (`E0272`, `E0275`, both unreleased) | refused, `E0346` |
| a pattern binding a name from before the `match`, the name read after it | `corvid run` read the pattern's value, a built program the one from before | refused, `E0347` |
| a pattern binding a name from before the `match`, the name not read after it | compiled, and ran alike on both engines | refused, `E0347` |
| one name twice in one pattern, `Both(n, n)` | compiled; the second silently won | refused, `E0347` |
| a later arm reading the name an earlier arm's failed guard left (`Ok(_) -> v` after `Ok(v) if ...`) | `corvid run` ran it; a build failed | refused, `E0346` |
| two arms binding one name, each read in its own arm | compiled | compiles; the two are now separate names |
| a name both sides of an `if ... else` bind, read after it | compiled | compiles: `if` is unchanged |

`E0272` and `E0274`, added since the last release, are retired before any release gave them: `E0346` refuses every read they refused.

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals", for the first and third rows: no built program ever ran the first, and the third gave two answers. Neither was a correct program on both engines.

It does not hold for the fourth, fifth and sixth rows. Those programs ran, the fourth and fifth alike on both engines and the sixth on the interpreter, and are refused now with no warning release first. They are refused together with the others because the checker cannot let a pattern take an outer name in one case and not the other without the name meaning two things, and each is fixed by one rename, which the error gives.

## Who is affected

A program that reads a pattern's name outside its arm, or whose pattern reuses a name already in use.

In this repository, counted on 2026-12-28 by running `corvid check` on every program it could be taken from: 288 `.cor` files under `examples/`, `std/`, `tests/`, `docs/` and `crates/`, 161 code blocks containing `match` in the Markdown under `docs/`, `examples/`, `learnings/` and `dev-log/`, and 514 Corvid programs containing `match` written as strings in the Rust tests. None of the examples, `std` modules, corpus programs or book and reference pages is refused. The only programs refused were ones written to hold the rules this replaces: tests of `E0271`, `E0272`, `E0274` and `E0275` on pattern names, and four native parity programs for a later arm's read. Each is rewritten here. Four code blocks in dated records (an earlier proposal, a learnings entry and a dev-log entry) show the old behaviour and now carry a note saying so.

The count reads strings a test writes out whole. A program a test assembles from pieces at run time is not in it; the full test suite in CI is the check for those.

## What to do

Where a name was read after the `match`, give the `match` the name:

```corvid
agent main() -> Int:
    r: Result<Int, Int> = Ok(4)
    v = match r:
        Ok(found) -> found
        Err(code) -> code
    return v + 1
```

Where a pattern reused a name, give the pattern another one. Where a later arm read an earlier arm's name, bind it in the later arm's own pattern: `Ok(v) -> v + 100` in place of `Ok(_) -> v + 100`.

## What was fixed

`corvid run` and a built program no longer give two answers for a name a pattern and the body both bound, and a built program no longer fails with "no variable for local ... compiler bug" on a pattern's name read after its `match`: neither program compiles.

On the interpreter, a pattern's names no longer stay bound after their arm. A function written later in the body does not capture them, and the values they held are released when the arm is done.

## What did not change

`if`, `else`, `for` and `while`, and the rules for names in them (`E0271`, `E0273`, `E0275`). A destructuring statement, `Order { id, total } = order`, still binds names of the body. A lambda's parameter, the name after `try ... else`, and a `replay` arm's capture still shadow an outer name.
