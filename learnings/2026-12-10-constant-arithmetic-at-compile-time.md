# 2026-12-10: arithmetic on constants is checked before the program runs

`Int` arithmetic written entirely as constants is worked out by the compiler. If it can never succeed, that is a compile error:

```text
[E0268] `9223372036854775807 + 1` can never succeed: it is integer overflow, a result that does not fit in an `Int`
[E0268] `10 / 0` can never succeed: it is division by zero
```

Before, both compiled and stopped the program when the line ran.

A refinement is checked against the result too: `Search("dune", 20 + 40)` is refused for a field declared `where between(1, 50)`.

Arithmetic that depends on a value known only when the program runs is checked then, as before. An `@wrapping` agent's arithmetic wraps and is not refused.
