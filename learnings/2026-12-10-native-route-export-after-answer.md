# 2026-12-10: a collector no longer slows a built server's answers

When a program's `traces:` block exports runs to a collector (`export: otlp(...)`), the server `corvid build --target=server` produces now answers each request as soon as the answer is ready. The run's trace reaches the collector afterwards, as under `corvid serve`. Before this, every answer waited for the collector, and a slow collector could push requests past the handler timeout.

The server keeps at most 256 runs finishing in the background and gives each 60 seconds. Past that limit, answers wait for their own runs, and the server's log says so.
