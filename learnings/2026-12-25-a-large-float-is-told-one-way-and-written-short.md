# A large `Float` is written short, and a `Float` too large for an `Int` is told one way

A `Float` is always written with a decimal point and the shortest digits that read back as the same number. From `0.0001` up to `1e16` it is written out; outside that, with an exponent:

```corvid
agent main() -> String:
    big = 1e300
    tiny = 0.00000025
    return big.to_string() + " " + tiny.to_string() + " " + 1.5.to_string()
```

prints `1.0e300 2.5e-7 1.5`, on `corvid run` and in a program built with `corvid build`. Before, `1e300` was written as 301 digits. `big.to_string().parse_float()` gives `big` again. JSON (a prompt's value, a trace) still writes `1e+300`.

A `Float` past the `Int` range given to `to_int_truncated()`, `floor()`, `ceil()` or `round()` stops the run on both engines with one arithmetic error:

```
`1.0e300.round()`: a Float outside the Int range, or not a finite number, cannot become an Int
```

The call and the value come first, so you can tell which conversion stopped ([naming the call](2026-12-26-a-refused-float-conversion-names-its-call.md)).

Before, the interpreter called it a type mismatch and printed every digit of the value, and a built program said something else.
