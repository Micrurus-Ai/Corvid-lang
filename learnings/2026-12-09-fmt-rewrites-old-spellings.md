# 2026-12-09: `corvid fmt` updates `fn` for you

Run it once in your project:

```
corvid fmt
```

It rewrites the old spellings and leaves everything else as it was:

| Before | After |
|---|---|
| `fn doubled(n: Int) -> Int:` | `calc doubled(n: Int) -> Int:` |
| `public fn doubled(...)` | `public calc doubled(...)` |
| `xs.map(fn (x) -> x * 2)` | `xs.map(x -> x * 2)` |
| `xs.fold(0, fn (sum, x) -> sum + x)` | `xs.fold(0, (sum, x) -> sum + x)` |
| `Low -> fn (x) -> x + 1` | `Low -> (x -> x + 1)` |

The rewritten file is checked to be the same program before it is saved. If the formatter cannot be sure, it leaves the file alone and tells you which one, so you can change that file by hand.

`corvid fmt --check` reports a file that still uses an old spelling.

Not rewritten: the `fn` lines under `import python "...":`, and anything inside a string or a comment.
