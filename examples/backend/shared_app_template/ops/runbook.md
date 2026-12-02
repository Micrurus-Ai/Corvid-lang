# Shared Backend App Template Runbook

## Purpose

This runbook defines the minimum operator contract every Phase 42 reference app
inherits: deterministic mock mode, explicit database migrations, trace capture,
eval promotion, approval-gated writes, and deployable local packaging.

## Local Boot

1. Generate the deployment files with `corvid deploy compose examples/backend/shared_app_template --out deploy/compose`, and set each variable its `.env.example` names.
2. Run `corvid check examples/backend/shared_app_template/src/main.cor`.
3. Run `corvid migrate status --dir examples/backend/shared_app_template/migrations --state examples/backend/shared_app_template/target/migrations.json`.
4. Run `corvid serve examples/backend/shared_app_template/src/main.cor`.
5. Verify `GET /healthz` and `GET /readyz` answer `200`, and `GET /openapi.json` lists the routes (see `crates/corvid-cli/src/serve_cmd.rs`).

## Deployment

1. Generate and build: `corvid deploy compose`, `corvid deploy paas` or
   `corvid deploy k8s` writes the files for the program as it is. A program
   with connectors states `--connector-mode`; the deploy never picks one.
2. Keep connectors in `mock` or `replay` until provider credentials, rate
   limits, replay policies, and approval sinks are configured.
3. Mount persistent storage at `/data` for database state and traces.
4. Expose only the HTTP port required by the runtime environment.

## Operational Checks

- Health and readiness: `GET /healthz` and `GET /readyz` answer `200` with an
  empty body once the server is listening; they do not report database,
  connector or migration state (see `crates/corvid-cli/src/serve_cmd.rs`).
  Check migrations with `corvid migrate status`.
- Route manifest: `GET /openapi.json` lists the routes and actions, and
  `GET /.well-known/corvid` serves the application contract with each route's
  and action's effects.
- Eval: `corvid eval examples/backend/shared_app_template/evals/template_eval.cor`.
- Trace fixture: `examples/backend/shared_app_template/traces/demo.lineage.jsonl`
  stays redacted and deterministic.

## Incident Response

1. Freeze external writes by restarting `corvid serve` with `--mode mock`; a
   program with connectors must state its mode, and serve has no default
   (see `crates/corvid-cli/src/cli/root.rs`, `serve --mode`).
2. Preserve the trace directory before restart.
3. Run evals against the last known-good trace bundle.
4. Inspect approval records before replaying any operation with side effects.
5. Promote a minimal redacted regression fixture before shipping the fix.

## Production Promotion Gate

Promotion from template to an app-specific backend requires:

- App-specific migrations and seed fixtures.
- At least three connector mocks.
- Approval contracts for every external write.
- Replay evidence for all durable jobs.
- Operator-owned secrets outside source control.
