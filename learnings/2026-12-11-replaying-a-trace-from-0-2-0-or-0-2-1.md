# 2026-12-11: replaying a trace from 0.2.0 or 0.2.1

A trace recorded by Corvid 0.2.0 or 0.2.1 replays on later builds, to the same result and the same recorded time. Those two releases did not write into the trace which program it is a run of, so name the file:

```console
$ corvid replay target/trace/run-1796988139898-0-dfb3b290.jsonl --source src/main.cor
replay completed: agent `main` -> "kept note 1 at 2026-12-11T11:22:19.899Z; 1 in all"
```

Without `--source` the replay is refused and tells you to add it. Traces from later releases name their program and need nothing extra.

A database those releases created is opened as it is: `corvid migrate status` finds its migrations applied.

Each build is now checked against what every earlier release wrote; [what may change](../docs/stability.md) says what that check covers.
