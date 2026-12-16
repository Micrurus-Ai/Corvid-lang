# `unwrap_or` builds

2026-12-16

A program that uses `.unwrap_or(fallback)` on an `Option` or a `Result` now builds with `corvid build`. Before, it ran on the interpreter only.

```corvid
agent main() -> Int:
    rows = {"a": [1, 2]}
    return rows["a"].unwrap_or([]).length() + "7".parse_int().unwrap_or(0)
```

- The fallback is always evaluated, found or not, on both tiers. For a fallback that is costly or has an effect, write a `match`, which evaluates only the arm it takes.
- Still on the interpreter, refused by name at build: `unwrap_or` on a value that carries its sources or is untrusted (`Grounded<Option<T>>`, `Tainted<...>`), and `unwrap_or` written inside a `match` arm's body.
