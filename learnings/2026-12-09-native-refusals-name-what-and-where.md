# 2026-12-09: a native refusal tells you where

When a program uses something native code does not run yet, the message now ends with the agent and the line:

```
error: `--target=native` refused: program calls `sort` on `List<String>`, which native code does not run yet (in `main`, line 3).
```

`corvid build` and the "running via interpreter" line of `corvid run` say the same. A method is always named; it used to print as "a builtin method" in some cases.

Limits today: the line is given for a program of one file. With imports the agent is named and the line is not. A refusal about a whole statement (destructuring, an `atomic:` block) names the agent only.
