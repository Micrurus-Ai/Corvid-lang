# A request `corvid serve` recorded replays without `--source`

A program that declares `traces:` has each request recorded as its own run. That run's trace now names the program it is a run of, as a trace made by `corvid run` does, so

```sh
corvid replay traces/<run-id>.jsonl
```

finds the program by itself. The trace holds the way from the traces directory to the source file, not a path of the machine that served it. Pass `--source <file>` to replay against another copy of the program, or when the traces or the program have moved apart.

A built server's traces do not name their program yet; replay them with `--source`.
