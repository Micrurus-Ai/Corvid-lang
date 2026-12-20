# A chained `if ... else` builds natively

`corvid build` now builds a program with a chained conditional or a `match` inside a `match` arm:

```corvid
agent size(n: Int) -> String:
    return "small" if n < 10 else "medium" if n < 100 else "large"
```

Before, `corvid build` refused it, and `corvid run` fell back to the interpreter and said so. Both engines give the same answer.
