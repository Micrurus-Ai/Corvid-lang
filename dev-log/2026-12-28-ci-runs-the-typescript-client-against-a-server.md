# CI runs the TypeScript client against a server

## What it is

`scripts/verify_generated_route_stream.py` calls a running `corvid serve` with the TypeScript client Corvid generates, and no workflow ran it. The market watchlist job now does, on every whole run. This is readiness item 723.

## Decisions

- **In the watchlist job.** It already has Node, `tsc`, Python and a built `corvid`, so the check costs one step and no new job.
- **One way to start a server.** The script had its own copy of what `serve` in `scripts/verify_reading_list.py` does. It now calls that one, which gained a place to send the server's log and stops a server that does not stop when asked.
- **A failure can be read from the run.** The script prints the server's log when any check fails, a server that never started included. The step has a limit of ten minutes, and the Node program one of two.
- **A refusal is part of it.** The program has a route that returns `Refused`, and the client reads its entry from `error.refused`. Until now that was tried only with a stand-in answer.

## Tested

On Windows: the script passes. With one expected value changed it fails, prints the server's log and leaves no server running.

## Not tested

- Linux, until the pull request's own run.
- A built server: the script starts `corvid serve` only.
- The other scripts that start a server through the shared `serve`. For them nothing changes unless the server does not stop within ten seconds.
