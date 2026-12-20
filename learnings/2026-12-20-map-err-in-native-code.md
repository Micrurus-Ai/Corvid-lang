# `map_err` in a built program

A program built with `corvid build` can turn one error into another:

```corvid
agent main() -> Int:
    seen = {"a": 4}
    found = seen.get("z").ok_or("z").map_err(e -> "lookup failed: " + e)
    return match found:
        Ok(n) -> n
        Err(message) -> message.length()
```

An `Ok` passes through unchanged. An `Err`'s error goes to the function, and the function's answer becomes the new error, as on the interpreter.
