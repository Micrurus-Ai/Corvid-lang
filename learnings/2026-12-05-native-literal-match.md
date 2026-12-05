# 2026-12-05: `match` on a number, a boolean or a text in a native binary

`corvid build` now compiles a `match` whose subject is an `Int`, a `Bool` or a `String`, with literal arms:

```corvid
return match label:
    "urgent" -> 3
    "soon" -> 2
    other -> other.length()
```

A literal inside another pattern works too: `Some(0) -> ...`.

Before, such a program built only for `corvid run`. A `match` on a grounded whole number or boolean compiles too, and a name an arm binds keeps the number's sources. Still on the interpreter only: a `match` on a `Float`, and on a `Decimal` or duration literal.
