# An error names a renamed import as your file writes it

When a file brings something in under another name, an error at a call of it now names what the file wrote, and its hint says what that stands for:

```corvid
import "./jobs" use nightly as overnight

agent run_it() -> Int:
    return overnight(1, 2)
```

```text
[E0201] error: wrong number of arguments to `overnight`
  Help: `overnight` is the agent `nightly` from `./jobs`; `overnight` takes 1 argument
  Note: expected 1, got 2
```

Before, the message said `nightly`, a name the file never writes. The same holds for a `schedule` line (`-> overnight(1, 2)`), a wrong argument type, a dangerous tool called without `approve`, a tainted argument to a dangerous tool, a call a branch on untrusted content chooses, and a call of a retired agent.

A renamed dangerous tool is still approved by its own name, since that is the label the running program checks:

```corvid
import "./jobs" use wipe as erase

agent run_it() -> Int:
    approve Wipe("r-1")
    return erase("r-1")
```

Without the `approve`, the hint says so: "`erase` is the tool `wipe` from `./jobs`; add `approve Wipe(arg1)` on the line before this call".

A call written with the module's own name (`use nightly`, or `jobs.nightly(...)` through `import "./jobs" as jobs`) keeps the message it had.
