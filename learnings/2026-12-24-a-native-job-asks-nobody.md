# A job run as compiled code refuses every approval

A job that `corvid jobs run` or `corvid schedule run` runs as the program's compiled job runner (`[jobs] run = "native"`) now refuses every approval it reaches, as a job run on the interpreter does. An untrusted MCP server's call answers:

```text
approval denied for MCP call `explain` on untrusted server `reviewed` (mark it trust = "autonomous" in corvid.toml to skip approval)
```

An `approve` statement is denied.

Before, the compiled runner took its approval from the environment it was started in. If the worker had `CORVID_APPROVE_AUTO=1` set, every approval a job reached was approved with nobody deciding. Now that variable has no effect on a job.

To let a job call a server, mark the server `trust = "autonomous"` in `corvid.toml`. Work that needs a person's yes belongs in an action behind `@approval(...)`, called by that person.
