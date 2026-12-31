# 2026-12-28: a refused `match` says which one, and why

When code generation refuses a `match`, it now uses the same words `corvid check --native` gives for that `match`. The refusal names the type matched on, and the arm and what in it native code does not run:

```text
↻ running via interpreter: native code could not build this program: a `match` on `List<Int>` is not one native code runs yet (line 11). ...
```

It used to say only "this match requires the interpreter" or "this pattern requires the interpreter", without saying which `match` or which arm.

The check refuses such a program before code generation starts, so these words reach you only when the two disagree. That is a bug in Corvid, and the line asks you to report it. Even then, it now says what to change.
