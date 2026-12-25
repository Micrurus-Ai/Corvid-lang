# A job's trace names its program

A durable job of a `@replayable` agent is recorded in `target/trace/jobs/<job id>.jsonl`. This holds whether the job runs on the interpreter or as the program's compiled job runner (`[jobs] run = "native"`).

The trace's header names the program it is a run of, so you can replay a job without saying where its program is:

```
corvid replay target/trace/jobs/job_1.jsonl
```

Before this change:

- An interpreter job's replay needed `--source`.
- A compiled job runner wrote no trace unless the program declared `traces:`.
