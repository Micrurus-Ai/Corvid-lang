# 2026-12-03: trace export to hosted collectors

`export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"), auth: header("x-honeycomb-team", secret("HONEYCOMB_API_KEY")))` sends exported runs to collectors that need an API key, such as Honeycomb, Grafana Cloud or Datadog. `bearer(secret(...))` and `basic(secret(...), secret(...))` work too, written exactly as a connector's `auth:` is. The secret is read when the program starts, and a missing one stops it, naming the secret. Its value is never printed or traced.
