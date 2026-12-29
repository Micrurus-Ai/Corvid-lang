# Turning traces off turns them off everywhere

`CORVID_TRACE_DISABLE=1` now keeps every run off the disk: `corvid run` on either engine, `corvid test`, `corvid eval`, `corvid act`, job workers, `corvid serve` and what you build. It wins over a program's `traces:` block. `CORVID_TRACE_PATH=run.jsonl` names the one file any of them records in.

A value such as `true` is refused, so a run is never recorded because of a spelling. A command that works from the trace it makes, such as `corvid run --live --record`, refuses before it runs.

If you had the variable set before, delete the old files under `target/trace`: most commands recorded anyway. The [observability guide](../docs/guides/observability.md#what-is-recorded-and-how-to-turn-it-off) lists what each command records.
