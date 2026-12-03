# 2026-12-02: Run export holds up when the collector is slow

- **`corvid serve` sends runs to your collector from a queue of 256, one at a time.**
  - A slow collector never slows a request.
  - If the collector falls that far behind, newer runs are dropped and the server reports how many.
  - Runs still queued are sent when the server stops.
- **Errors never print the collector's address,** because it can carry credentials. They name the environment variable instead.
- **Each `traces:` item can appear only once.** Writing `location:`, `keep:` or `export:` twice is an error.
- **Two things to know:**
  - a durable action that pauses for an approval or a job is sent when it finishes;
  - collectors that need an authorization header, as most hosted ones do, cannot be reached yet. Header support is planned.
