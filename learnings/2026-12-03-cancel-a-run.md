# 2026-12-03: Cancel a run you started

A run started with `Prefer: respond-async` can now be cancelled with `POST /runs/<run>/cancel`. The contract lists this URL under each action's `progress`.

- Work already in flight finishes, and nothing new starts.
- The run ends `cancelled`, and its counts show what finished.
- A durable run that is still waiting on its provider is cancelled at once and never runs again.

The whole protocol is described in [action runs](../docs/reference/action-runs.md).
