# Turning traces off turns them off for every command

This page is the record the next release's notes copy, under "what was fixed" and "what changed meaning". It is not a release's notes by itself.

## If you set `CORVID_TRACE_DISABLE=1`

You may have been recorded anyway. `docs/guides/observability.md` said the variable turns recording off. Up to and including 0.2.7-beta.2 only native code read it. These commands wrote a trace with it set: `corvid run` when the interpreter ran the program, `corvid test`, `corvid eval`, `corvid act`, a job worker for each `@replayable` job the interpreter ran, and `corvid serve` when the program declares a `traces:` folder.

A trace holds what the run was given and what it answered. To remove the old ones, delete these:

- in each project, the folder `target/trace` (on macOS and Linux `rm -r target/trace`, in PowerShell `Remove-Item -Recurse target/trace`). It holds job traces too, in `target/trace/jobs`, under the folder the worker was started in;
- for a program you serve with `corvid serve`, the files ending `.jsonl` and the folders ending `.values` in the folder its `traces:` block names.

Nothing in Corvid needs them. Deleting them only means those runs can no longer be replayed or looked at.

## What changed

| | Before | Now |
| --- | --- | --- |
| `CORVID_TRACE_DISABLE=1` | read by native code only | read by every command that records a run; it wins over `CORVID_TRACE_PATH` and over a program's `traces:` block |
| `CORVID_TRACE_PATH` | read by native code only | read by every command that records a run |
| `CORVID_TRACE_DISABLE` set to anything but `1`, `0` or nothing, such as `true` | recorded as usual | refused as the command, the program or the server starts, naming the values it takes |
| `CORVID_TRACE_PATH` set but empty | native code recorded nothing and said nothing | refused as it starts |
| a built server with `CORVID_TRACE_PATH` | removed the file as it started | adds to the file and never removes it |
| `corvid run --live --record`, `corvid test --from-traces --promote`, `corvid verify` and `corvid-shadow start` with recording off | recorded anyway, or failed after the run | refused before they run anything |
| `corvid run --live --record` with `CORVID_TRACE_PATH` on native code | took the answers of an older run | takes this run's, from the named file |

`traces: none` covers what it covered: the program you serve or build. The guide and the first-app chapter now say so.

## Which promise this keeps

[What may change](../stability.md), "What is not covered": behaviour that contradicts the reference is a bug and is fixed, and the release notes say so. The guide promised the off switch; the commands did not keep it. The refusals of `true` and of an empty path do change what a program started that way does, so they are in the table above. Set `1`, or remove the variable.
