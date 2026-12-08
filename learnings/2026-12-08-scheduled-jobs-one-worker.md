# 2026-12-08: a scheduled job is a durable job

```corvid
schedule "0 8 * * *" zone "UTC" -> daily_brief("morning"):
    missed: run once
    retries: 3
```

A job fired by `corvid schedule run` now runs exactly as one started with `corvid jobs run`:

- Its model and tool calls are journaled. A retry replays what already ran instead of paying for it again.
- It uses the project's models: recorded answers in a new project, your configured provider otherwise.
- The project's `[io]` and `[http]` policies in `corvid.toml` apply to it.
- A `with batch` prompt works inside it.
- A schedule that names an action runs it as an action.

Before, a scheduled job had none of these. If a schedule of yours called a model and failed with "no model configured", this is the fix.
