# `parse_float` in a built program

A program built with `corvid build` can read a decimal number from text:

```corvid
agent main() -> Float:
    return " 2.5 ".parse_float().unwrap_or(0.0)
```

It reads the same texts as the interpreter, and a text that is not a number gives the same error: ``not a number: `2,5` ``.
