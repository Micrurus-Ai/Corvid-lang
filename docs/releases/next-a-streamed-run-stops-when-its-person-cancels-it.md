# A built program's stream stops when its run is cancelled

This page is the record the next release's notes copy under its own heading, because what a built program does changes. It is not a release's notes by itself.

## What changed

A server built with `corvid build --target=server` gives a run receipt (`Prefer: respond-async`) for an action that answers a stream, as `corvid serve` does. Before, it answered `501 run_receipts_not_built`.

In a built program, a stream's model and tool calls now stop when the person who started the run cancels it, as they do on the interpreter. Before, the calls inside a stream were still made after the cancel, and the stream could end as `completed`.

## Who is affected

A built server whose actions answer a stream. A request that asked for a receipt was refused before, so no working program relied on it. A run of a stream that its person cancels now makes no further calls, which is what `corvid serve` already did.

## What to do

Nothing. Rebuild to get the change.
