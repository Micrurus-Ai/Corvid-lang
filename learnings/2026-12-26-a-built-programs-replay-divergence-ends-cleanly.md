# A built program's replay that diverges ends cleanly

When a built program replays a recording and the run goes another way, it prints Corvid's divergence message and exits with status 1, as every other failure of a built program does:

```text
corvid: replay divergence at step 12 (line 13 of the trace): the trace recorded `tool_call` next, and this run did `run_completed` (ok=true result=true error=<none>).
  recorded: {"args":[],"tool":"answer"}
```

Before, the message was followed by a line from Rust's own runtime ("fatal runtime error: failed to initiate panic"), and the program ended by an abort, with no exit status.
