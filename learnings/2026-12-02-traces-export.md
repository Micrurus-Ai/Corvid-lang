# 2026-12-02: Send each run to your OpenTelemetry collector

A `traces:` block can now export each finished run to an OpenTelemetry collector:

```text
traces:
    location: env("TRACE_DIR")
    keep: 720 hours
    export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"))
```

- `corvid serve` sends each request's run after answering it, and a compiled program sends its run when it ends.
- The run's lineage is redacted before it leaves, and is sent as OTLP/HTTP to `<address>/v1/traces` and `<address>/v1/metrics`.
- The address always comes from the environment variable you name. If it is not set, the program does not start and says which variable is missing.
- Without `export:`, nothing is sent.
