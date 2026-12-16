# `corvid check` now checks a call of a function that is not a name

2026-12-16

A call like `steps[0](5)` or `make()(5)`, where the function comes from a list or from another call, was not checked. Wrong arguments passed, and so did calling something that is not a function.

Now such a call is checked like any other:

```corvid
calc double(n: Int) -> Int:
    return n * 2

agent main() -> Int:
    steps = [double]
    return steps[0]("five")
```

`corvid check` points at `"five"` with error `E0208`, a type mismatch: expected `Int`, got `String`.

Three mistakes are caught that were not: a wrong argument type, a wrong number of arguments, and a call of a value that is not a function. The call also has its result's type, so using the result wrongly is caught too.

## If your program is newly refused

It had one of those mistakes. The first three fail or misbehave when run; fix the call the message points at. A program whose calls were right is not affected.
