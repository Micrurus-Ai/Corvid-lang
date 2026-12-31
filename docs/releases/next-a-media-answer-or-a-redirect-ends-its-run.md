# A media answer or a redirect ends its run in a built server's trace

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

A built server (`corvid build --target server`) now records the end of a run whose route answers with media, or with a page that moves the browser on (`303`). The run's `run_completed` event carries the handler's result, as under `corvid serve`. Before, such a run's trace had no end, and replay could not recover its result.

## What did not change

The answers themselves: the status, the headers and the body are the same on both servers as before. Nothing under `corvid serve` changed.
