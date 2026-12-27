# Splitting on an empty separator stops with one sentence

`"a".split("")` stops a program, on the interpreter and in a built program, with the same sentence:

```text
`split` needs a non-empty separator: to walk a string's characters, write `for c in s`
```

Before, the interpreter called it a type mismatch, and a built program printed `split requires a non-empty separator` and then crashed. A built program now stops as it does for any other run-time error, with exit status 1.

Nothing else a program does changes. The rest of this work is a check for people working on Corvid: every program with a `main` in the book, `examples/` and `tests/corpus` is now run on both engines and compared (`python3 scripts/both_engines.py --cli <corvid>`). What it found is in `tests/both_engines/known_differences.txt`, and the plan is `docs/proposals/one-meaning-for-both-engines.md`.
