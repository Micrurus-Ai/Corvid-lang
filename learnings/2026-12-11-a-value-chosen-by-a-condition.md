# 2026-12-11: choose a value with `if ... else`

```corvid-fragment
state = "finished" if book.finished else "to read"
books = count.to_string() + (" book" if count == 1 else " books")
share = 0 if people == 0 else total / people
size = "small" if n < 10 else "medium" if n < 100 else "large"
```

- `a if condition else b` is `a` when the condition holds, `b` when it does not.
- Only the chosen side runs, so `share` never divides by zero.
- The condition must be a `Bool`. There is no "truthy" value.
- Both sides must have the same type, and `else` is required.
- Inside a larger expression, put it in brackets.
- For several cases, or to take a value apart, use `match`.

A chain (the `size` line) runs on the interpreter for now: `corvid run` uses it and says so, and `corvid build` refuses the program and names the line. The other three lines compile.
