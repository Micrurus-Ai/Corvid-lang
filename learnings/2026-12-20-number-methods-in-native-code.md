# Number methods in a built program

`min` and `max` on an `Int`, and `abs`, `min`, `max` and `pow` on a `Float`, run in a program built with `corvid build`, with the same answer as on the interpreter, to the last digit:

```corvid
cap = score.min(100)
root = 2.0.pow(0.5)    # 1.4142135623730951 on both
```

`abs` and `pow` on an `Int`, and `sqrt`, can stop a program, and still run on the interpreter only; a build says so by name.
