# A pattern's name belongs to its arm

A name a `match` pattern binds lives in its own arm. The arm's guard and its result read it, and it ends with the arm. Two arms may use one name, each for its own value and its own type:

```corvid
agent size(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> v * 2
        Ok(v) -> v + 100
        Err(v) -> v.length()
```

The value you want after a `match` is the `match`'s own. Give it a name:

```corvid
agent next(r: Result<Int, Int>) -> Int:
    v = match r:
        Ok(found) -> found
        Err(code) -> 0 - code
    return v + 1
```

## What is refused

Reading a pattern's name after the `match`, or in another arm:

```text
[E0346] error: `v` is read outside the match arm that binds it: the pattern on line 5 gives `v` a value for its own arm only, so here it holds nothing
  Help: give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`
```

A pattern that takes a name already in use where the `match` is written (a name of the body, a parameter, a loop variable, a lambda's parameter, a name an enclosing arm bound), or binds one name twice:

```text
[E0347] error: this pattern binds `v`, and `v` already has a value here, given on line 3. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use
  Help: give the pattern another name, and read that name inside the arm: for example `inner_v`
```

Both are said by `corvid check`, and by `corvid run` and `corvid build` before either engine runs.

## What did not change

`if`, `else` and loops. A name both sides of an `if ... else` give a value is a name of the body and is read after it. A destructuring statement, `Order { id, total } = order`, binds names of the body too.

## Why

Before, a pattern's name was a name of the whole body. `return v + 1` after `Ok(v) -> v` and `Err(v) -> v` ran on the interpreter, and a built program refused it as a compiler bug. With `v` also bound before the `match`, the interpreter read the pattern's value after it and a built program the earlier one. Now neither program compiles, and the two engines cannot disagree about a name that no longer exists there.

`E0272` and `E0274`, which refused some reads of a pattern's name outside its arm, are retired: `E0346` refuses every such read.
