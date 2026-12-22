# A collector is given two seconds to take a connection

This page is the record the next release's notes copy under "what changed". It is not a release's notes by itself.

## What changed

A program whose `traces:` block has `export: otlp(...)` gives its collector two seconds to take a connection. The whole send still has ten. A collector that does not take the connection in time fails that run's export, which is said once in the log as before:

```text
corvid serve: could not export the run `runs/…jsonl`: OTLP HTTP export failed: …
```

`corvid serve` sends up to eight finished runs to the collector at once, taken from its queue of 256 in order. Before, it sent one at a time.

## What it means for you

- A collector that is down, or that drops connections, is reported within about two seconds of each request's answer, on `corvid serve`, a built server and a compiled program alike. Before, a dropped connection took ten seconds per run, and `corvid serve` reported each run only after every one before it.
- A collector that takes more than two seconds to accept a connection now has its runs refused, where before it had up to ten.
- Runs may reach the collector in a different order than they finished. Each span carries its own start and end times.

## What did not change

Answers: both servers answer a request before its run is sent. The queue's size, what is dropped when it is full, and the runs sent when the server stops are as before.
