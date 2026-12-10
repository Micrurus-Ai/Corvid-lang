# 2026-12-09: lambdas drop `fn`

```corvid
agent main() -> Int:
    xs = [1, 2, 3]
    doubled = xs.map(x -> x * 2)
    total = doubled.fold(0, (sum, x) -> sum + x)
    return total
```

The forms:

- `x -> x + 1` for one parameter
- `(a, b) -> a + b` for several
- `() -> 42` for none
- `(n: Int) -> n + 1` with a type

`fn (x) -> x * 2` still compiles in this release, with warning `W0212`, and stops compiling in the next.

Two places need parentheses around a lambda, because an arrow there already means something:

```corvid
step = match level:
    Low -> (x -> x + 1)                    # an arm's result
    High if xs.any(x -> x > 2) -> (x -> x)  # inside the call's brackets no parentheses are needed
```

- as a `match` arm's result, and
- as the value after `try ... else`.

In a guard, `Low if ready -> 1` still means the guard `ready` and the result `1`.
