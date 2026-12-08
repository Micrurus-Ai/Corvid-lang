# 2026-12-09: run a project's jobs as compiled code

One line in `corvid.toml` moves a project's durable jobs from the interpreter to compiled code:

```toml
[jobs]
run = "native"
```

`corvid jobs run --source src/main.cor --state jobs.sqlite` then builds the program's job runner when it starts and runs each job in its own process. Each job's model and tool calls are journaled as before. A `with batch` prompt waits with its worker released, and a job that crashes fails on its own (`AgentNative`) while the worker goes on.

A job naming an action still runs through the action path on the interpreter. A program that cannot be compiled is refused when the worker starts, with the reason; it never falls back to the interpreter silently.

Leave the setting out, or write `run = "interpreter"`, and jobs run on the interpreter as before. Both give a job the same outcome.

`corvid schedule run` follows the same setting.

Not yet: `corvid serve` still runs its jobs on the interpreter, and a program that calls its own Rust tools cannot choose `native`.
