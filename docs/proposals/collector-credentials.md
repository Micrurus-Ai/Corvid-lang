# Credentials for the trace collector

Status: built 2026-12-03 (CC-1, CC-2); proposed 2026-12-02 and agreed by frontend development 2026-12-03. Shared grammar: frontend development parses `traces:` too, so it is built one working day after this is posted unless they object.

## The problem

Lineage L4 shipped `export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"))`. It sets only the collector's address. Honeycomb, Grafana Cloud, Datadog, New Relic and most other hosted collectors refuse a request without an API key in a header, so today a Corvid program can export only to a collector on its own network. The observability guide states this as a narrowing.

## The design

The credential is written exactly as a connector's is, with the same three forms and the same `secret(...)` reference:

```text
traces:
    location: env("TRACE_DIR")
    keep: 720 hours
    export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"), auth: header("x-honeycomb-team", secret("HONEYCOMB_API_KEY")))

connector github:
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
```

- **The forms:** `auth: bearer(secret("NAME"))`, `auth: header("Header-Name", secret("NAME"))` and `auth: basic(secret("USER"), secret("PASS"))`. These are the connector forms (`connector_auth` in the grammar), parsed by the same rule and lowered to the same `ConnectorAuth`.
- **Where the secret comes from:** the runtime's secret store, the one connectors read through `secrets.read_env`. The value goes only into the request header. It is never printed, traced or put in an error.
- **When a secret is missing:** startup stops, naming the secret, as an unset address variable does today. A program never starts and then quietly drops its runs.
- **Without `auth:`:** no credential is sent. Leaving it out is a valid choice, since a collector on the program's own network needs none. It is not a consequential default the author did not choose.

Grammar:

```text
traces_item ::= ...
              | 'export' ':' 'otlp' '(' 'env' '(' STRING ')' [',' 'auth' ':' connector_auth] ')' NEWLINE
```

## The three tiers

- **Backend:** one way to write a credential across connectors and the collector. A reviewer who knows `auth: bearer(secret(...))` from a connector reads this one without docs.
- **Frontend:** nothing changes for a screen. The application contract does not carry trace export, and a secret's name never reaches the client.
- **AI:** none directly. Exported runs are what an operations assistant reads from the team's collector, so being able to reach a hosted collector is what makes that possible.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| `headers: env("OTEL_EXPORTER_OTLP_HEADERS")`, the OpenTelemetry `name=value,...` string | A second spelling for a credential. The value is a plain environment string rather than a named secret, so the secret store's rules (never logged, redacted in traces) would not apply. It also hides which header carries the key. |
| Read `OTEL_EXPORTER_OTLP_HEADERS` when it is set | An environment variable alone would change what the program sends and to whom. That is the hidden-default pattern L4 already refused for the address. |
| Several `auth:` items | No hosted collector needs two credentials. If one does, the item can become a list without breaking the single form. |
| A written header value, `header("x-key", "abc")` | It puts a credential in source. The connector grammar already refuses this, for the same reason. |

## Slices

- [x] CC-1 (2026-12-03). Parser, checker and IR: `auth:` inside `otlp(...)`, through the connector rule. A secret name is checked as a connector's is. `TracesDeclaration` carries the auth and the grammar reference is updated.
- [x] CC-2 (2026-12-03). Runtime: `RunExporter` resolves the auth from the secret store at startup, refusing to start on a missing secret, and attaches the header to both signals. Tests: serve and a compiled binary each send the header to a local collector, and a missing secret stops each by name.

## Non-scope

- Header values that are not credentials, such as Honeycomb Classic's dataset header. None is required by a current collector.
- mTLS client certificates for the collector.
- gRPC OTLP. Export stays OTLP/HTTP JSON.
