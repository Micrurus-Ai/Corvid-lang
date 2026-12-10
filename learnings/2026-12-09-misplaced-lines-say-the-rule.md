# 2026-12-09: a match arm gives a value, and a test's setup comes first

Two rules now explain themselves when broken.

A match arm is one expression. To return what a match gives, put `return` before it:

```corvid
agent area(s: Shape) -> Int:
    return match s:
        Circle(r) -> r * r * 3
        Square(side) -> side * side
```

Writing `Circle(r) -> return r * r * 3` is `E0058`, and an arm with an indented block of statements is `E0059`: move the statements into a `calc` or an `agent` and call it from the arm.

In a `test` or `eval`, setup lines come before the first `assert`. A setup line after it is `E0060`: move it up, or start another test.

Blocks as match arms and setup between assertions are planned; both messages say so.
