# 2026-12-28: a built program shows where a run-time error happened

```
$ corvid build src/main.cor && ./target/bin/main
error: arithmetic error: modulo by zero
 --> src/counting.cor:2:12
  |
2 |     return n % d
  |            ^^^^^
```

A built program that stops on a division by zero, an overflow, a `Float` that is not a finite number, or a number method that fails now shows the file, line and source line, as `corvid run` does. That includes an agent in an imported module. Before, a built program said `corvid: runtime error: modulo by zero, at line 3`, and nothing about the place at all for an imported module.

If a script of yours reads a built program's errors, look for `error:` where it looked for `corvid: runtime error:`. The exit status is still 1.
