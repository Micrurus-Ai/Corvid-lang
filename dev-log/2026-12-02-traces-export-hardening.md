# 2026-12-02: Make run export hold up under load and keep credentials out of errors

**What changed (follow-up to lineage L4, from the Mac session's review of #161).**
- **`corvid serve` sends runs from one bounded queue.**
  - Each finished request's run goes into a queue of 256, and one sender task, started with the first run, posts them to the collector one at a time.
  - Before this, every request spawned its own export task. A slow or unreachable collector under heavy load would have piled up unbounded tasks and connections.
  - When the queue is full, newer runs are dropped and counted. The count is reported at the first drop and at every power of two after it, so a long outage is visible without flooding the log.
  - On shutdown the server closes the queue and waits for the runs still in it to be sent.
- **No collector address in an error.**
  - The address can carry credentials, so the client-setup error names only the variable.
  - An HTTP failure is reported through `reqwest::Error::without_url`.
- **A repeated `traces:` item is refused.** A second `location:`, `keep:` or `export:` is a parse error naming the item. Before this, the last one silently won. Test: `a_repeated_traces_item_is_refused`.
- **The guide states the limits:**
  - the queue and what happens when it fills;
  - a paused durable action is sent when it finishes;
  - a collector that needs an authorization header cannot be reached yet.

  The headers widening is filed on the roadmap as a `- [ ]` item. It is shared grammar, so it is proposed to frontend development first.

**What we found.**
- The review asked for a native test, and writing it caught a real bug, fixed in #161 before it merged: a compiled program that declared `export:` crashed when it exited.
  - The generated `main` registers shutdown with `atexit`.
  - glibc's `exit` destroys the exiting thread's thread-locals before it runs `atexit` handlers, so entering Tokio there panics.
  - The run is now sent from a fresh thread with its own runtime.
- The lesson: anything that runs at process exit must not rely on the main thread's thread-locals.

**Alternatives considered for the queue.**
- Unbounded spawning: rejected, since it has no ceiling under load.
- Exporting before responding: rejected, since a slow collector would slow every request.
- A bounded queue that drops what doesn't fit, and reports it, keeps requests fast and memory fixed, and makes any lost runs visible.
