# 2026-12-16: `join` on a list of strings runs in native code

```corvid
agent greeting(names: List<String>) -> String:
    return "Hello, " + names.join(" and ")
```

This now compiles with `corvid build`, and runs natively under `corvid run`. Before, a program that called `join` ran on the interpreter only, and `corvid build` refused it by name.

- The result is the same on both: the pieces in order, the separator between them, an empty string for an empty list.
- Not yet: `std:ui` still does not build as native code. `join` was its first refusal; the next is a function passed as a value that takes text and gives a record, which native code does not run yet.
