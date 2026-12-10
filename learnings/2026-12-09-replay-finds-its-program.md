# 2026-12-09: replay a run without naming its source

```sh
corvid run
corvid trace list
corvid replay target/trace/<trace-id>.jsonl
```

A trace made by `corvid run` now names the program it is a run of, so `corvid replay` needs no `--source`, with `--model` and `--mutate` too. The trace stores the way from itself to the source file, so a project you move or send to someone still replays.

Pass `--source <file>` for a trace that names no program (an older one, or one from a compiled binary run on its own), or to replay against another copy of the program.

When the program has changed since the recording, replay stops and says where: the step, the line of the trace, what was recorded there and what the run did instead.
