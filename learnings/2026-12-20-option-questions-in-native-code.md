# `is_some`, `is_none` and `ok_or` in a built program

A program built with `corvid build` can ask an `Option` whether it holds a value, and turn it into a `Result`:

```corvid
agent main() -> Int:
    seen = {"a": 4}
    if seen.get("a").is_some():
        return seen.get("z").ok_or("missing").unwrap_or(0)
    return 0
```

Each answers as it does on the interpreter.
