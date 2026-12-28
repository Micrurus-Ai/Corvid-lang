# A built server stops a call its caller left

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

When a caller closes its connection before a plain call answers, a server built with `corvid build --target=server` now stops the call, as `corvid serve` does:

| The caller leaves | before | now |
| --- | --- | --- |
| A signed-in person's action | ran on until it ended or met the 30-second handler limit | stopped, and its record says `cancelled`, "the caller left before this call answered" |
| A route that is not an action, or an action called by nobody signed in | ran on until it ended or met the 30-second handler limit | stopped |

What the call did before it stopped is kept. A run started with `Prefer: respond-async`, and a stream, are unchanged.

## Why

A built server did work for nobody: model calls, writes and their cost, after the caller had gone. The same program stopped that work on `corvid serve`.

## Who is affected

A program whose callers close their connection before the answer and that relied on a built server finishing the work anyway. Such work should be started as a run, with `Prefer: respond-async`, which goes on whether or not anyone waits, on both servers.
