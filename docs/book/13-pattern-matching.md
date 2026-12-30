# Pattern matching

Every `corvid`-tagged block compiles through the real driver in CI;
the deliberately-failing block is pinned to keep failing.

## `match` form

`match` is an expression: arms are `pattern -> expr`, tried in
order. It is **exhaustiveness-checked** — the compiler refuses a sum
match that doesn't cover every variant (or carry a catch-all).

```corvid
choice Status:
    Pending
    Approved(approver: String)
    Denied(reason: String, code: Int)

agent describe(s: Status) -> String:
    return match s:
        Pending -> "waiting"
        Approved(who) -> "approved by " + who
        Denied(reason, code) -> "denied: " + reason + " #" + code.to_string()
```

## Patterns

```corvid
choice Status:
    Pending
    Approved(approver: String)
    Denied(reason: String, code: Int)

type Claim:
    urgent: Bool
    amount: Float

agent tour(n: Int, c: Claim, o: Option<Int>, s: Status) -> String:
    # literal arms + guards + wildcard
    size = match n:
        0 -> "zero"
        x if x > 100 -> "big"
        _ -> "small"

    # record destructure: literal fields, shorthand binding, `..` rest
    claim = match c:
        Claim { urgent: true, amount } -> "urgent " + amount.to_string()
        Claim { .. } -> "routine"

    # Option / Result are just sum types underneath
    count = match o:
        Some(x) -> x
        None -> 0

    # binding the matched value with `@`
    kind = match s:
        v @ Approved(_) -> "an approval"
        other -> "something else"

    return size + claim + count.to_string() + kind
```

A bare name in a pattern is a **unit-variant test** when it resolves
to a variant (`Pending`), and a **binding** otherwise (`other`).
A guard can call an agent with the values bound by its pattern. Corvid tries matching arms in source order. If a guard returns `false`, evaluation continues with the next arm.

Guarded arms never count toward exhaustiveness — a guard can fail.

## A pattern's names belong to its arm

A name a pattern binds lives in its own arm: the arm's guard and its
result read it, and it ends with the arm. So two arms may use one name,
each for its own value, of its own type:

```corvid
agent size(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> v * 2
        Ok(v) -> v + 100
        Err(v) -> v.length()
```

What you want after a `match` is the `match`'s own value. Give it a name:

```corvid
agent next(r: Result<Int, Int>) -> Int:
    v = match r:
        Ok(found) -> found
        Err(code) -> 0 - code
    return v + 1
```

Reading a pattern's name after the `match`, or in another arm, does not
compile. The arm that bound it may not be the one that ran:

```corvid-error E0346
agent next(r: Result<Int, Int>) -> Int:
    match r:
        Ok(v) -> v
        Err(v) -> v
    return v + 1
```

```text
error: `v` is read outside the match arm that binds it: the pattern on line 4 gives `v` a value for its own arm only, so here it holds nothing
    Help: give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`
```

A pattern's name is always new. It cannot take a name that already has a
value where the `match` is written (a name of the body, a parameter, a
loop variable, a lambda's parameter or a name an enclosing arm bound),
and one pattern cannot bind a name twice:

```corvid-error E0347
agent next(r: Result<Int, Int>) -> Int:
    count = 100
    step = match r:
        Ok(count) -> count
        Err(_) -> 0
    return count + step
```

```text
error: this pattern binds `count`, and `count` already has a value here, given on line 2. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use
    Help: give the pattern another name, and read that name inside the arm: for example `inner_count`
```

This is where `match` differs from `if`. A name both sides of an
`if ... else` give a value is a name of the body, and is read after it:

```corvid
agent label(ready: Bool) -> String:
    if ready:
        word = "go"
    else:
        word = "wait"
    return word
```

## Exhaustiveness

This block is compiled in CI and pinned to KEEP failing:

```corvid-error E0401
choice Status:
    Pending
    Approved(approver: String)
    Denied(reason: String)

agent main(s: Status) -> String:
    return match s:
        Pending -> "waiting"
        Approved(who) -> who
```

```text
error: non-exhaustive match: missing `Denied(_)`
    Help: add the missing arm(s), or a final `_ -> ...` catch-all
```

`Option` needs `Some(_)` + `None`; `Result` needs `Ok(_)` + `Err(_)`;
`Bool` needs `true` + `false`; every other scrutinee type needs a
catch-all arm (`_` or a binding).

## Destructuring bindings

Keyword-free destructuring in statement position shares the
`Type { ... }` surface with named struct literals (compiled in
CI). The pattern must be IRREFUTABLE — bare names, `field: name`
renames, and `..` only; anything refutable belongs in `match`:

```corvid
type Decision:
    refund: Bool
    amount: Float

agent apply(d: Decision) -> Float:
    Decision { refund, amount, .. } = d
    if refund:
        return amount
    return 0.0
```

## What this replaced

Until this slice, the shipped consumption story for Option/Result
was `?` propagation only — an `Err` could be forwarded but never
inspected. `match` closes that gap: branching on WHICH error
occurred, defaulting a `None` at the point of use, and modelling
state machines over sum types are all first-class now.
