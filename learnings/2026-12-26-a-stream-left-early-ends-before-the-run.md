# A stream left early is recorded before its run completes, with other runs going at once

A program that leaves a streamed prompt early records that model call when the stream stops: what it received, its chunk boundaries and its `llm.usage`.

```corvid
prompt explain(topic: String) -> Stream<String>:
    """Explain {topic}"""

agent main() -> String:
    early = ""
    for piece in explain("moons"):
        early = early + piece
        break
    return early
```

On the interpreter the run waits for that record before it writes `run_completed`, so the call is in the trace before the run's end, and a replay finds it. This now holds while other runs leave streams at the same time, as requests to `corvid serve` or tests running together do. Each run waits for its own streams only.

Before, the wait was shared by the whole process. A run that finished first could take another run's stopping stream to wait for. The other run then completed with its call recorded after its `run_completed`, or not yet recorded when the trace was read.

A built program needs no wait: it lets the stream go and records the call on the program's own thread, before the run returns.

Not covered yet, on the interpreter:

- a stream kept in a local (`s = explain(x)`) and left early is held until the run ends, so its call can still be recorded after `run_completed`;
- the same holds for a stream the entry agent returns when its reader drops it early.

Both are on the backend roadmap.
