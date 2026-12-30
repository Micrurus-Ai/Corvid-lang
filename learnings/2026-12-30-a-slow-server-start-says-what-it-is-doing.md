# A slow server start says what it is doing

A built server that has not started listening three seconds after it was started says which step it is on, and says so again every ten seconds:

```text
corvid: still starting, 3 s in: checking its settings and tables
```

A quick start prints nothing new. If you see this line, the step it names is where the time goes: a database that does not answer, a busy machine, or a new build being scanned as it first runs.
