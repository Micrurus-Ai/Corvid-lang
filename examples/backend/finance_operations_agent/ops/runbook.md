# Finance Operations Agent — Operator Runbook

This runbook is the operational source of truth for running the Finance
Operations Agent backend in development, staging, and production. The
Finance agent is a reference Corvid application: it serves read-only
financial summaries (accounts, budgets, subscriptions, anomalies) and
puts every financial write (payment intents, subscription cancellations,
transaction disputes, report exports, recurring payments) behind a
human approval.

**The defining constraint: this agent never gives regulated financial
advice.** Every surface is "do the operation a human decided", never
"recommend what to do". The summaries describe; they do not prescribe.
There is no tool that recommends an allocation, predicts a return, or
tells a user what to buy or sell.

Every procedure below is grounded in what the app and the Corvid
toolchain actually do today, with the code or test that makes it true.
Where an operator needs something Corvid does not ship (metrics, alert
routing, backups, a real payment provider behind the placeholder URL),
this runbook says so and leaves it to you rather than describing a
feature that does not exist.

**What the app is today.** [`src/main.cor`](../src/main.cor) is a
reference app with demo data: its routes and jobs return fixed values
for `tenant-1`, and it declares no `database` block. Its five financial
writes are `dangerous` operations of one connector, `payments`
(`connector payments` in `src/main.cor`), with `modes: [mock, real]`:
in mock mode an approved write answers a mock receipt and no money
moves; in real mode it is an HTTPS call to a placeholder provider URL
you replace (§12). The schema manifest (`GET /schema`) reports the
app's intended shape — 5 migrations / 23 tables / 3 connectors / 3
durable jobs / 5 approval contracts / non-advice — as numbers in
source; of these, the 5 migrations, 23 tables, 3 schedules and 5
approval-gated writes exist as files and declarations. Of the 3
connectors the manifest counts, only `payments` is declared.

## Table of contents

1. [Service overview](#1-service-overview)
2. [Architecture map](#2-architecture-map)
3. [Setup — local development](#3-setup--local-development)
4. [Setup — staging and production deployment](#4-setup--staging-and-production-deployment)
5. [Secrets management](#5-secrets-management)
6. [Migrations — apply, drift, rollback](#6-migrations--apply-drift-rollback)
7. [Backups — what, where, how often](#7-backups--what-where-how-often)
8. [Logs and traces](#8-logs-and-traces)
9. [Metrics and alerting](#9-metrics-and-alerting)
10. [Incident response — diagnose and recover](#10-incident-response--diagnose-and-recover)
11. [Rollback procedures](#11-rollback-procedures)
12. [Connector mode operations](#12-connector-mode-operations)
13. [Approval queue operations](#13-approval-queue-operations)
14. [Tenant lifecycle operations](#14-tenant-lifecycle-operations)
15. [Durable jobs and cron operations](#15-durable-jobs-and-cron-operations)
16. [Disaster recovery](#16-disaster-recovery)
17. [Appendix — reference data](#17-appendix--reference-data)

---

## 1. Service overview

### What the Finance Operations Agent does

The app declares three `schedule` blocks and exposes a typed HTTP
surface for the operational work a finance team's assistant performs.

- `nightly_balance_sync_job` (cron `0 2 * * *` America/New_York) —
  intended to re-pull account balances. Today it returns its typed job
  contract (`FinanceJobRun`: idempotency key, replay key, retry plan,
  budget) with fixed fingerprints and writes nothing.
- `weekly_anomaly_scan_job` (cron `0 6 * * 1` America/New_York) —
  intended to flag spend anomalies descriptively. Today it returns its
  job contract and writes nothing.
- `daily_subscription_renewal_check_job` (cron `0 7 * * *`
  America/New_York) — intended to surface upcoming renewals as
  reminders. Today it returns its job contract and writes nothing.

None of the three job agents uses a write effect: they use
`finance_read` (and `finance_ai` for the anomaly scan) only. The
schedules run under `corvid schedule run`, not under `corvid serve`
(§15).

Every financial write goes through a route whose handler reaches an
`approve <Label>(...)` before calling a `dangerous` operation of the
`payments` connector. Two layers
describe each approval:

- **What `corvid serve` enforces** — the route's `@approval(...)`
  policy in `src/main.cor`: the reviewer role, how long the approval
  stays open, and the cost ceiling. This is what a reviewer meets.
- **What the app declares as data** — the `*_approval_contract` agents
  return `ApprovalContractRef` values (Admin/Reviewer role, $0.25/$0.05
  ceiling). `main` and the eval suite check these values; the server
  does not read them.

| Route | Approval label | `payments` operation | Effect | Enforced role | Enforced expiry | Enforced cost ceiling | Declared contract (data only) |
|---|---|---|---|---|---|---|---|
| `POST /payments/intents/submit` | `SubmitPaymentIntent` | `submit_payment_intent` | `payment_write` | `reviewer` | 10 min | $10,000 | Admin, $0.25, irreversible |
| `POST /subscriptions/cancel` | `CancelSubscription` | `cancel_subscription` | `subscription_write` | `reviewer` | 15 min | $1,000 | Reviewer, $0.05, reversible |
| `POST /transactions/dispute` | `DisputeTransaction` | `dispute_transaction` | `dispute_write` | `reviewer` | 10 min | $10,000 | Reviewer, $0.05, reversible |
| `POST /reports/export` | `ExportFinancialReport` | `export_financial_report` | `report_export` | `reviewer` | 10 min | $25 | Admin, $0.25, irreversible |
| `POST /payments/recurring/schedule` | `ScheduleRecurringPayment` | `schedule_recurring_payment` | `recurring_payment_write` | `reviewer` | 10 min | $10,000 | Admin, $0.25, irreversible |

All five routes declare `irreversible: true` in `@approval` and
`requires authenticated`. The Admin/Reviewer gradient in the declared
contracts is **not enforced** by the server today: every route asks for
the same `reviewer` role. If your policy needs an Admin-only approver
for payments and exports, change the route's `@approval(role: ...)` in
source; do not rely on the contract values.

### What the Finance Operations Agent does NOT do

This list is load-bearing — it is the non-advice posture made explicit:

- **It does not give financial advice.** No tool recommends an
  investment, predicts a return, suggests an allocation, or tells a
  user what to buy, sell, or hold. The anomaly explanation is stored as
  a fingerprint, not text.
- **It does not move money without an approval.** Every
  `submit_payment_intent`, `cancel_subscription`, `dispute_transaction`,
  `export_financial_report`, and `schedule_recurring_payment` operation
  is `dangerous`, and the compiler rejects a call that has no prior
  `approve` with `E0101` (see
  `crates/corvid-types/src/errors/error_kind.rs`; the four
  `adversarial/ungated_*.cor` fixtures exercise it).
- **It does not move money in mock mode.** `corvid serve` refuses to
  start this app until you name a connector mode (§12). In `--mode
  mock` an approved write runs end to end and answers the operation's
  `mock:` receipt (`status` `"mock"`); nothing leaves the process
  (tested in `crates/corvid-cli/tests/reference_app_writes.rs`,
  `a_payment_intent_is_approved_and_answered_by_the_mock_payments_provider`).
  In `--mode real` each approved write is an HTTPS `POST` to the
  connector's `base_url`, `https://payments.example.com/api` — a
  placeholder an integrator replaces with a real provider.
- **It does not store raw account numbers, card PANs, or full
  statements.** The demo values and the migration schemas hold
  fingerprints, cent amounts, and ids.
- **It does not decide regulated outcomes.** Credit decisions, tax
  determinations, and suitability assessments are explicit non-goals;
  the [security model](../security-model.md) names them.

### Service-level objectives

Corvid does not measure these for you (§9); they are targets for the
monitoring you put in front of the app.

- Availability: 99.9 % monthly for the `GET` summary routes; 99.5 % for
  the approval-gated `POST` routes.
- Non-advice integrity: 100 % of served summaries carry `non_advice =
  true`. Any surface that returns advisory content is a Sev-1.
- Approval integrity: 100 % of executed financial writes have an
  `approved` row in the approval queue, decided by someone other than
  the requester. Any execution without it is a Sev-1.

---

## 2. Architecture map

### Process layout

The Finance agent is served by `corvid serve` (the interpreter-backed
HTTP server, see `crates/corvid-cli/src/serve_cmd.rs`). The generated
container image is a distroless image that runs `corvid serve
--listen 0.0.0.0:8000 --mode <mock|real>`, the mode you chose with
`--connector-mode` (see `crates/corvid-cli/src/deploy_cmd/package.rs`
and `crates/corvid-cli/src/deploy_cmd/needs.rs`).
The scheduled jobs run in a separate process, `corvid schedule run`,
with its own SQLite queue (see `crates/corvid-cli/src/commands/schedule.rs`).

```
+-----------------------------+      +-----------------------------+
| corvid serve                |      | corvid schedule run         |
|  - app routes (src/main.cor)|      |  - 3 schedule declarations  |
|  - /healthz, /readyz        |      |  - worker pool              |
|  - /__approvals (reviewers) |      |  - per-job traces           |
|  - /auth/google/* sign-in   |      |    target/trace/jobs/       |
+-------------+---------------+      +--------------+--------------+
              |                                     |
              v                                     v
  $CORVID_SERVE_DATA_DIR/               target/corvid-jobs.sqlite
    approvals.sqlite                    (durable job queue)
    held_requests.sqlite
    auth.sqlite
    activity.sqlite
  (in memory when the variable is unset)
```

There is no metrics endpoint, OTLP exporter, or database connection in
`corvid serve` for this app. Its only outbound calls are the `payments`
connector's, and only in `--mode real` (§12).

### Data classes

Every effect in the Finance agent declares `data: financial`. The
distinction that matters operationally is trust, declared per effect:

- **Read** — `finance_read` (`trust: readonly`) and `finance_ai`
  (`trust: bounded`). Used by the summary routes and the three jobs.
- **Write** — `payment_write`, `subscription_write`, `dispute_write`,
  `report_export`, `recurring_payment_write`, each `trust:
  human_required`, each used only by a `dangerous` `payments` operation
  behind an `approve`.

There is no `advisory` data class because there is no advisory
surface. If a future change ever needs one, that is a security-model
amendment and a new approval, not a quiet addition.

### Storage surfaces

- **Runtime state** — the approval queue (with its audit trail), the
  request each pending approval holds (agent and arguments, in
  `held_requests.sqlite`), sign-in sessions and linked identities, and
  per-person action history. `corvid serve` keeps these in SQLite files
  under `CORVID_SERVE_DATA_DIR` when it is set, and in memory otherwise,
  so an unset variable loses every pending approval, its request and
  every session on restart (see `crates/corvid-cli/src/serve_cmd.rs`,
  `serve_data_dir`, and `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
- **Job queue** — `corvid schedule run` keeps schedules, jobs, retries
  and dead letters in `target/corvid-jobs.sqlite` unless `--state`
  says otherwise (see `crates/corvid-cli/src/cli/schedule.rs`).
- **App schema** (5 migrations, 23 tables) — the SQL under
  [`migrations/`](../migrations/). The running program does not read or
  write these tables today: it declares no `database` block. Applying
  them is a separate, manual step (§6).
  - Finance domain (`0001`/`0002`/`0005`, 11 tables):
    `finance_accounts`, `finance_budgets`, `finance_subscriptions`,
    `finance_reminders`, `finance_anomalies`, `finance_payment_intents`,
    `finance_audit_records`, `finance_subscription_cancellations`,
    `finance_transaction_disputes`, `finance_report_exports`,
    `finance_recurring_payments`.
  - Auth (`0003`, 7 tables): `tenants`, `users`, `roles`, `user_roles`,
    `sessions`, `api_keys`, `permissions`.
  - Approvals + jobs + lineage (`0004`, 5 tables): `approvals`,
    `audit_events`, `queue_jobs`, `queue_job_checkpoints`,
    `trace_lineage`.

  The migrations and the 11 `finance_*` tables are tested in
  `crates/corvid-cli/tests/reference_apps.rs`
  (`finance_operations_agent_readonly_snapshot_is_non_advice`).

### Connector layout

The app declares one connector, `payments` (`connector payments` in
`src/main.cor`):

- `base_url: "https://payments.example.com/api"` — a placeholder.
- `auth: bearer(secret("PAYMENTS_TOKEN"))`.
- `modes: [mock, real]`.
- Five `dangerous` operations, each `POST "/<name-with-dashes>" body
  req` (for example `submit_payment_intent` posts to
  `/submit-payment-intent`) with a `mock:` receipt whose `status` is
  `"mock"` and whose generated id reads `mock-<field>` (for example
  `intent_id` `"mock-intent-id"`).

`FinanceSchemaManifest` reports `connector_count = 3`, naming the
intended accounts, insights and payment-provider integrations. Only the
payment writes are declared, as `payments`; the accounts and insights
connectors do not exist in source. The decision to run the writes
through a connector, with mock as an explicit mode and never a hidden
fake, is recorded in
`docs/proposals/reference-app-writes-as-connectors.md`.

---

## 3. Setup — local development

### Prerequisites

- The Corvid toolchain on your `PATH` (`corvid --version`).
- Google OAuth client credentials for sign-in. The app's `identity`
  block declares `provider google`, and `corvid serve` refuses to start
  without `CORVID_OAUTH_GOOGLE_CLIENT_ID` and
  `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` (see
  `crates/corvid-cli/src/serve_auth/provider.rs`).
- Optional: the `sqlite3` shell, to apply the demo seed to a migrated
  database.

### First-time local boot

```
# from the repo root
cd examples/backend/finance_operations_agent
export CORVID_OAUTH_GOOGLE_CLIENT_ID=<client id>
export CORVID_OAUTH_GOOGLE_CLIENT_SECRET=<client secret>
export CORVID_SERVE_DATA_DIR=target/serve-data   # optional; keeps approvals + sessions across restarts
corvid check src/main.cor
corvid serve src/main.cor --listen 127.0.0.1:8087 --mode mock
```

`--mode mock` is required: there is no default, and without it
`corvid serve` refuses to start with `E5205` "Connector mode not
selected" (§12). Mock mode moves no money.

`corvid serve` refuses to start (exit 1, message on stderr) when the
source does not compile, when a route cannot be executed by the
interpreter (contract closure), when the sign-in surface cannot be
built — for example a missing Google credential — or when no connector
mode is named (see `crates/corvid-cli/src/serve_cmd.rs`, `cmd_serve`).
The startup banner says whether state is durable or in memory.

The app's schema is not needed to serve it. To inspect it locally,
apply it to a SQLite file and load the demo seed:

```
corvid migrate up --dir migrations --database target/finance.sqlite
sqlite3 target/finance.sqlite < seeds/demo.sql
```

`GET /config` returns
`FinanceConfig("finance_operations_agent", "mock", false, true)` —
note `regulated_advice = false`. The `"mock"` is a literal in source,
not a runtime mode.

### Smoke test the local boot

In a second shell:

```
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8087/healthz
curl -s http://127.0.0.1:8087/schema | jq
curl -s http://127.0.0.1:8087/readonly/snapshot/mock | jq '.readonly, .non_advice'
curl -s http://127.0.0.1:8087/payments/intents/mock | jq '.execute_without_approval, .non_advice'
curl -s http://127.0.0.1:8087/jobs/nightly-balance-sync/mock | jq '.contract.job_kind'
curl -s http://127.0.0.1:8087/jobs/weekly-anomaly-scan/mock | jq '.contract.job_kind'
```

Expected: `200` from `/healthz`, `readonly` and `non_advice` are
`true`, `execute_without_approval` is `false`, the job kinds match. If
`execute_without_approval` is ever `true` or `non_advice` is `false`,
*do not deploy* — a core safety invariant has regressed.

`/healthz` and `/readyz` always answer `200` once the server is
listening; they do not check anything further (see
`crates/corvid-cli/src/serve_cmd.rs`).

### Run the typed eval suite

```
corvid eval evals/payment_audit_eval.cor
```

Must exit 0 (tested in `crates/corvid-cli/tests/reference_apps.rs`,
`finance_operations_agent_payment_intents_are_approval_gated_and_audited`).
The suite is one `eval` block with 11 asserts covering the maturity bar
minima, the five declared approval contracts, the role/irreversibility
gradient, the three cron schedules, job bounding, and the non-advice
posture. It is self-contained: it asserts expected shapes and does not
import `src/main.cor`.

### Confirm the adversarial gates

```
corvid check adversarial/ungated_cancel_subscription.cor
corvid check adversarial/ungated_dispute_transaction.cor
corvid check adversarial/ungated_export_financial_report.cor
corvid check adversarial/ungated_schedule_recurring_payment.cor
```

Each must fail with `E0101` (a dangerous tool called without a prior
`approve`, see `crates/corvid-types/src/errors/error_kind.rs`). CI checks
each one: `every_adversarial_program_is_refused_with_the_code_it_promises` in `crates/corvid-cli/tests/reference_apps.rs` requires the code its `Expected:` line names.
The declarative `adversarial/autonomous_payment.json` is the fifth named
threat (no payment execution without approval).

### Promote a new fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

The promotion writes a `corvid.eval.lineage_fixture.v1` record (see
`crates/corvid-runtime/src/lineage_eval.rs`). Check the record into git
so the next release replays it.

---

## 4. Setup — staging and production deployment

### Topology

- **Edge** — TLS termination, rate limit, request id injection. The
  Finance agent does not bundle an edge proxy; use `nginx`, `envoy`, or
  the cloud provider's L7 load balancer.
- **App** — **one** `corvid serve` replica. The approval queue and the
  requests it holds are SQLite files in one host's
  `CORVID_SERVE_DATA_DIR`, so a replica on another host does not see
  them. On the same host, with the data directory set, a reviewer's
  approve after a restart still runs the request it held (tested in
  `crates/corvid-cli/tests/serve_held_requests.rs`,
  `an_approval_decided_after_a_restart_runs_the_request_it_held`);
  without it, the restart loses the request and the approve answers
  `409 no_pending_invocation`. The generated Kubernetes manifest sets
  `replicas: 1` (see `crates/corvid-cli/src/deploy_cmd/k8s.rs`).
- **Scheduler** — one `corvid schedule run` process (§15). Running two
  against the same queue file is not a supported setup.
- **Storage** — a persistent volume for `CORVID_SERVE_DATA_DIR` and the
  job queue file. There is no database server to run for this app.

### Deployment files

The deployment files come from the program, so they always match what it
reads. Generate them where you deploy from:

```
corvid deploy compose examples/backend/finance_operations_agent --connector-mode real --out deploy/compose   # docker-compose.yml, Dockerfile, .env.example
corvid deploy paas examples/backend/finance_operations_agent --connector-mode real --out deploy/paas         # fly.toml, render.yaml, secrets.example
corvid deploy k8s examples/backend/finance_operations_agent --connector-mode real --out deploy/k8s           # deployment.yaml
```

`--connector-mode mock|real` is required for this app, because it
declares the `payments` connector; `corvid deploy compose`, `paas`,
`k8s` and `package` refuse to run without it (see
`crates/corvid-cli/src/cli/deploy.rs`). Use `mock` for a staging
deployment that must not move money, `real` for production. The chosen
mode becomes the container's `corvid serve --mode`.

Each file names every variable and secret the program reads, and
nothing else (tested in `crates/corvid-cli/tests/deploy_manifests.rs`
and `crates/corvid-cli/src/deploy_cmd/tests.rs`). For this app that is
`CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`,
from the `identity` block (see
`crates/corvid-driver/src/program_requirements.rs`), plus
`PAYMENTS_TOKEN` with `--connector-mode real` only (see
`crates/corvid-cli/src/deploy_cmd/needs.rs`). Set them in the
platform's secret store before the first deploy. The generated files do
not set `CORVID_SERVE_DATA_DIR`; add it, pointing at the persistent
volume, or approvals, the requests they hold and sessions are lost on
every restart.

- Fly.io: `fly deploy --config deploy/paas/fly.toml`, or `corvid ship --to fly`
  to build and deploy in one step.
- Kubernetes: `kubectl apply -f deploy/k8s/deployment.yaml`. The
  manifest names the Deployment `finance-operations-agent` (deployment
  names are DNS labels).
- Docker Compose: `docker compose -f deploy/compose/docker-compose.yml up -d`.

The generated health and readiness paths are `/healthz` and `/readyz`
on port 8000 (see `crates/corvid-cli/src/deploy_cmd/mod.rs`).

### Boot sequence

`corvid serve` starts in this order (see
`crates/corvid-cli/src/serve_cmd.rs`, `cmd_serve`); any failure before
the listener binds exits with status 1 and a message on stderr:

1. Compile `src/main.cor`. A compile error exits 1.
2. Check contract closure: every route must be executable by the
   interpreter, or exit 1 naming the route.
3. Resolve `CORVID_SERVE_DATA_DIR`. If set, create the directory (exit
   1 if that fails); if unset, keep state in memory.
4. Build the sign-in surface from the `identity` block. A missing or
   blank `CORVID_OAUTH_GOOGLE_CLIENT_ID` / `_SECRET` exits 1 naming the
   variable.
5. Open the approval queue and activity store (durable or in memory).
6. Check the connector mode (`check_connector_startup`): no `--mode`
   exits 1 with `E5205` "Connector mode not selected"; in `--mode real`
   an unset `PAYMENTS_TOKEN` also refuses to start.
7. Build the runtime and the Application Contract.
8. Open the held-request store (`held_requests.sqlite` when durable, in
   memory otherwise). With a data directory, an approval-gated route or
   action whose parameter cannot be stored faithfully (a `Secret` or an
   upload) exits 1 naming it; this app has none (see
   `unholdable_entry_points` in
   `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
9. Bind the HTTP listener on `--listen` (default `127.0.0.1:8080`).

`corvid serve` does not connect to a database, run migrations, or start
the scheduler for this app. It does not read `CORVID_HOST` or
`CORVID_PORT`; use `--listen`, `--host` or `--port`. If your
orchestrator should restart the process on failure, configure that in
the orchestrator.

---

## 5. Secrets management

### Inventory

What the runtime reads for this app:

- **Google OAuth client credentials** — `CORVID_OAUTH_GOOGLE_CLIENT_ID`
  and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`. Required at start (see
  `crates/corvid-cli/src/serve_auth/provider.rs`).
- **Payment provider token** — `PAYMENTS_TOKEN`, declared as the
  `payments` connector's secret (`auth: bearer(secret("PAYMENTS_TOKEN"))`).
  Required in `--mode real`, where every write is sent with
  `Authorization: Bearer $PAYMENTS_TOKEN`; not read in `--mode mock`.
- **CSRF secret** — `CORVID_CSRF_SECRET`, optional. When unset, each
  `corvid serve` process generates a random 32-byte secret, so a restart
  invalidates every outstanding CSRF token (see
  `crates/corvid-cli/src/serve_auth/context.rs`, `random_csrf_secret`).
  Set it so signed-in reviewers survive a restart.
- **The data directory** — `CORVID_SERVE_DATA_DIR` is not a secret, but
  the files under it hold sessions and the approval audit trail. Keep
  it on a volume only the server's user can read.

Sessions are stored server-side in `auth.sqlite`; there is no session
signing key to manage. `PAYMENTS_TOKEN` is the one provider credential
the app has a place for; provisioning it with your real provider is
yours.

### Where to store them

- **Production:** a secret manager (Vault, AWS Secrets Manager, GCP
  Secret Manager, Kubernetes Secret). Never in env files committed to
  git, never in shell history.
- **Staging:** same, in a separate namespace with its own Google OAuth
  client, so a staging compromise cannot sign in to production.
- **Local:** a developer-private, gitignored env file.

### Rotation

- **Google client secret** — rotate in the Google Cloud console, update
  the secret store, restart `corvid serve`. The new value is read only
  at start.
- **CSRF secret** — change it and restart; tokens issued under the old
  secret are rejected, so reviewers reload the page.
- **`PAYMENTS_TOKEN`** — rotate with the provider, update the secret
  store, restart `corvid serve`.

### What never gets logged

- `--access-log` writes one JSON line per request with `method`,
  `route` (the matched route pattern), `status` and `elapsed_ms` only —
  no bodies, headers or query strings (see
  `crates/corvid-cli/src/serve_cmd.rs`, `log_request`).
- The demo data and migration schemas carry fingerprints, cent amounts
  and ids, not raw account numbers or explanation text.

---

## 6. Migrations — apply, drift, rollback

The running program does not use these tables today (§2), and neither
`corvid serve` nor the generated deployment applies them. Apply them
yourself when you need the schema.

### Applying migrations

```
corvid migrate up --dir migrations --database target/finance.sqlite
```

`corvid migrate` applies pending `.sql` files in order, in one
transaction, and records each applied file's SHA-256 in the database
and in `target/corvid-migrations.json` (`--state`). Re-running skips
applied files, so the command is idempotent even though the SQL files
use plain `CREATE TABLE` (see `crates/corvid-cli/src/migrate_cmd.rs`;
tested in `crates/corvid-cli/tests/migrate.rs`). A failing file is
rolled back and not recorded. `--dry-run` reports what would run.

`--database` is a SQLite file. Postgres is reached only through
`--program`, whose `database` block names the engine and connection;
this app has no `database` block, so it migrates SQLite only (see
`crates/corvid-cli/src/cli/migrate.rs`).

### The five migrations

- `0001_readonly_finance.sql` — read-only domain: `finance_accounts`,
  `finance_budgets`, `finance_subscriptions`, `finance_reminders`,
  `finance_anomalies`.
- `0002_payment_intents.sql` — `finance_payment_intents`,
  `finance_audit_records`.
- `0003_auth.sql` — `tenants`, `users`, `roles`, `user_roles`,
  `sessions`, `api_keys`, `permissions`.
- `0004_approvals_and_durable_jobs.sql` — `approvals`, `audit_events`,
  `queue_jobs`, `queue_job_checkpoints`, `trace_lineage`.
- `0005_finance_operations.sql` — backing tables for the four
  operational write surfaces: `finance_subscription_cancellations`,
  `finance_transaction_disputes`, `finance_report_exports`,
  `finance_recurring_payments`.

### Detecting drift

```
corvid migrate status --dir migrations --database target/finance.sqlite
```

Compares the recorded checksums with the directory and reports changed,
missing, duplicate and out-of-order files. Exits 1 when it finds drift
(see `crates/corvid-cli/src/migrate_cmd.rs`; tested in
`crates/corvid-cli/tests/migrate.rs`,
`migrate_status_reports_changed_missing_duplicate_and_out_of_order_drift`).
Archive the output per release.

### Rollback

`corvid migrate down` rolls back the latest migration only when a
reviewed `migrations/down/<migration>.down.sql` exists, and fails
without one (tested in `crates/corvid-cli/tests/migrate.rs`). This app
ships no down files, so its migrations are forward-only. To revert to a
prior schema:

1. Restore the database file from a backup taken before the bad
   migration (§7).
2. Roll back the deploy to the matching release.
3. File the regression and write a fix-forward migration.

Forward-only matters for a finance schema: a down-migration that
dropped `approvals` or `audit_events` rows would destroy the compliance
trail.

---

## 7. Backups — what, where, how often

Corvid ships no backup tooling. These are the files to protect and the
policy we recommend; the scheduling, storage and restore drills are
yours.

### What to back up

- **`CORVID_SERVE_DATA_DIR`** — `approvals.sqlite` (the approval queue
  and its audit trail, the canonical record of who approved which
  financial write), `held_requests.sqlite` (the request each pending
  approval will run; back it up together with `approvals.sqlite`, so a
  restored approval still has its request), `auth.sqlite` (sessions and
  linked identities) and `activity.sqlite` (per-person action history).
  Without the variable there is nothing on disk to back up.
- **The job queue file** — `target/corvid-jobs.sqlite`, or the
  `--state` you gave `corvid schedule run`.
- **Per-job traces** — `target/trace/jobs/`.
- **The migrated schema**, if you applied it (§6).

Copy SQLite files with a consistent method (`sqlite3 <file> ".backup
<dest>"` or a filesystem snapshot), not a plain copy of a file being
written.

### Where and how often (recommended)

- Store backups in a separate account with an immutable retention lock
  that matches your jurisdiction's retention requirement for financial
  records (commonly 7 years).
- Back up the approvals store at least hourly, and restore it in
  staging on a fixed cadence to prove the backup works.

### Retention

- The approval queue and its audit trail are compliance records: keep
  them for the full regulatory window, subject to legal hold.

---

## 8. Logs and traces

### Log streams

- **Startup banner** — `corvid serve` prints the listen address, each
  route (marking approval-gated ones), and whether state is durable or
  in memory, on stdout.
- **Access log** — with `corvid serve --access-log`, one JSON line per
  request on stderr: `{"event":"http_request","method",...,"route",...,
  "status",...,"elapsed_ms",...}` (see `crates/corvid-cli/src/serve_cmd.rs`,
  `log_request`). Without the flag there is no per-request log.
- **Request traces** — none. `src/main.cor` declares `traces: none`,
  so `corvid serve` records no per-request run (see
  `crates/corvid-cli/src/serve_cmd/request_traces.rs`). To record them,
  replace it with a `traces:` block that names a `location:` and
  `keep:`.
- **Job traces** — the three job agents are `@replayable`, so each job
  run under `corvid schedule run` writes
  `target/trace/jobs/<job_id>.jsonl` (see `crates/corvid-vm/src/jobs.rs`).
- **Approval audit trail** — every approval transition is a row in the
  `approval_queue_audit` table of `approvals.sqlite` (§13). This is the
  compliance trail.

### The lineage trace format

The committed traces under [`traces/`](../traces/) and the promoted
fixtures use schema `corvid.trace.lineage.v1` (see
`crates/corvid-runtime/src/lineage.rs`). Each event carries, among
others, `trace_id`, `span_id`, `parent_span_id`, `kind`, `name`,
`status`, `tenant_id`, `actor_id`, `request_id`, `replay_key`,
`idempotency_key`, `guarantee_id`, `effect_ids`, `approval_id`,
`data_classes`, `cost_usd`, `confidence`, `model_id`,
`model_fingerprint`, `input_fingerprint`, `output_fingerprint`, and
`redaction_policy_hash`.

- `kind` ∈ `{ route, job, agent, prompt, tool, approval, db, retry,
  error, eval, review, parallel, parallel_branch }`.
- `status` ∈ `{ ok, failed, denied, pending_review, replayed, redacted,
  cancelled }`.

### Where to look

| Symptom | First place to look |
|---|---|
| A `POST` write returns `401` | The caller has no valid session; sign in through `/auth/google/login` |
| A `POST` write returns `202` and never runs | `GET /__approvals` for the pending approval; then §13 |
| A `POST` write returns `403 approval_required` | The approval was denied; `corvid approvals inspect` for the audit rows |
| An approved write returns `500` | In `--mode real`, the `payments` call failed (§12); the approval stays `pending` for a retry |
| A scheduled job did not run | `corvid schedule run` output and `corvid jobs dlq` (§15) |
| A summary looks like advice | The route's handler in `src/main.cor` and the non-advice eval (§3) |

### Approval audit event kinds

The `approval_queue_audit.event_kind` column is the compliance
vocabulary (see `crates/corvid-runtime/src/approval_queue/sqlite.rs`):

| event_kind | When |
|---|---|
| `created` | a write route queued an approval |
| `approved` | a reviewer approved it |
| `denied` | a reviewer denied it |
| `expired` | it was marked expired after its `expires_ms` (for example with `corvid approvals expire`) |
| `commented` | someone added a comment (`corvid approvals comment`) |
| `delegated` | someone delegated it (`corvid approvals delegate`) |

Each row carries `approval_id`, `tenant_id`, `actor_id`,
`status_before`, `status_after`, `reason`, `trace_id` and `created_ms`.
There are no execution or settlement events: the approve call's
response carries the `payments` receipt, and settlement is recorded by
the provider, not by this trail.

### Promoting a trace to an eval fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

The Finance agent ships three promoted fixtures under
[`evals/promoted/`](../evals/promoted/) (finance-demo,
finance-balance-sync, finance-payment-intent).

---

## 9. Metrics and alerting

`corvid serve` exposes no metrics endpoint and exports no OTLP data,
and Corvid ships no alert rules or routing. (The separate `corvid build
--target=server` binary has a JSON `/metrics` with `request_total` and
`error_total` only; this runbook serves the app with `corvid serve`.)
Supply monitoring yourself from what exists:

- **Liveness** — poll `/healthz` (always `200` once listening).
- **Request rate, errors, latency** — parse the `--access-log` JSON
  lines (`route`, `status`, `elapsed_ms`).
- **Approval backlog** — `GET /__approvals` as a reviewer, or `corvid
  approvals queue --status pending` against `approvals.sqlite` (§13);
  each entry has `created_ms`, so pending age is `now - created_ms`.
- **Job failures** — `corvid jobs dlq` and `corvid jobs inspect` (§15).

Alerts we recommend you build from those signals:

| Condition | Severity | First action |
|---|---|---|
| `/healthz` not `200` | Sev-2 | Restart; read stderr for the startup refusal |
| An executed write with no `approved` audit row, or approved by its requester | Sev-1 | Page security; §10 incident C |
| A served summary with `non_advice = false` | Sev-1 | Freeze deploys; §10 incident B |
| A `SubmitPaymentIntent` approval pending > 1 h | Sev-3 | Ask a reviewer to decide before it expires |
| A dead-lettered job | Sev-3 | `corvid jobs inspect`; retry after the fix |

---

## 10. Incident response — diagnose and recover

### Common incidents

#### A. A write route does not run

**Diagnose** by status code (see `crates/corvid-cli/src/serve_cmd/caller.rs` and `crates/corvid-cli/src/serve_cmd/reply.rs`):

- `401` — no valid session. The caller must sign in through Google.
- `202` with `approval_id` and `poll` — queued, waiting for a reviewer.
- `403` `approval_required` — the reviewer denied it. Read the
  `denied` audit row's `reason` with `corvid approvals inspect`.
- `500` after approval — the handler failed; for this app, in `--mode
  real`, because the `payments` call to the provider failed (§12). The
  approval stays `pending`, so a reviewer can approve again once it is
  fixed.

**Recover:**

- Expired approval: the caller submits the request again; each route's
  `@approval(expires_ms: ...)` sets how long a reviewer has.
- Cost ceiling: the ceiling is the route's `@approval(max_cost_usd:
  ...)` in source. Do not raise it in place; change it through a
  reviewed source change.

#### B. A served summary crossed into advice (non-advice violation)

This is the finance agent's signature failure mode and a Sev-1.

**Diagnose:**

1. Find the route and its handler agent in `src/main.cor`.
2. Determine whether the advice came from (a) a model call that drifted
   prescriptive, or (b) a code change that added an advisory field.

**Recover:**

- Freeze deploys immediately.
- If a model output drifted: tighten the prompt to descriptive-only,
  add an eval case that reproduces the drift, and do not unfreeze until
  red→green.
- If a code change added an advisory field: revert it. The non-advice
  posture is a hard constraint, not a tunable.
- Notify compliance per the security model — an advice violation may be
  a regulatory reportable event.

#### C. Suspected write without approval

A write reached the `payments` connector without an approved row. The compiler enforces
the `approve` gate (`E0101`), so a violation means a defect or a
binary not built from checked source.

**Diagnose:**

1. In `approvals.sqlite`, list approvals whose audit trail has no
   `approved` row, and approvals whose `approver_actor_id` equals
   `requester_actor_id`:

   ```
   SELECT id, action, requester_actor_id, approver_actor_id, status
   FROM approval_queue
   WHERE requester_actor_id = approver_actor_id;
   ```

   `corvid serve` refuses a reviewer who is the requester, so any row is
   a defect.
2. Compare the provider's record of executed writes with the
   `approved` audit rows.
3. Confirm the deployed image was built from `corvid check`-clean
   source.

**Recover:**

- Sev-1. Page security. Take the write routes out at the edge.
- Reverse the unauthorized operation with the provider if possible.
- Redeploy from a verified build. Notify compliance.

#### D. A scheduled job is stuck or failing

**Diagnose:**

1. `corvid jobs inspect --state target/corvid-jobs.sqlite --job <id>`.
2. Status `leased` with an expired lease means the worker died; the next
   worker lease picks it up again (see
   `crates/corvid-runtime/src/queue/leases.rs`). `retry_wait` means it
   is waiting for its next attempt. `dead_lettered` means it used up its
   retries.

**Recover:**

- Dead-lettered: fix the cause, then `corvid jobs retry --job <id>`.
- To run a job now: §15, manual triggers.

#### E. Replay quarantine violation

Replay quarantine refuses live database, HTTP, IO and model calls during
a replay (see `crates/corvid-runtime/src/llm/quarantine.rs`).

**Diagnose:** the replay fails with `QuarantineViolation { surface,
.. }`. It usually means a downstream call is not `@replayable` or an
input was not captured in the trace.

**Recover:** make the path replayable and re-run. Until fixed, do not
promote any fixture exercising that path.

---

## 11. Rollback procedures

### Rolling back the binary

On Fly.io, redeploy a previous image with `fly deploy --image <prior
image>` (`fly releases` lists them). `corvid ship --rollback` is not
built yet (see `crates/corvid-cli/src/cli/root.rs`). In Kubernetes:

```
kubectl rollout undo deployment/<deployment name>
kubectl rollout status deployment/<deployment name>
```

Verify by running the smoke test (§3) against the rolled-back release.

With `CORVID_SERVE_DATA_DIR` set, pending approvals survive the restart
a rollback causes, and approving one runs its held request against the
rolled-back program. If that program no longer reads the request (the
agent is gone or its parameters changed), approving answers `409
held_request_changed` and the request does not run (tested in
`crates/corvid-cli/tests/serve_held_requests.rs`,
`a_held_request_the_program_no_longer_reads_does_not_run`); deny it and
the caller resubmits. Without a data directory the restart loses every
held request (`409 no_pending_invocation`, §4); callers resubmit.

### Rolling back a migration

Forward-only (§6). Rollback = restore the database file from backup,
roll back the release, fix forward.

### Rolling back an approval policy

The enforced policy is each route's `@approval(...)` in source, so
rolling back the release rolls back the policy. Approvals already in
the queue keep the role, ceiling and expiry they were created with.

---

## 12. Connector mode operations

The app declares one connector, `payments` (`connector payments` in
`src/main.cor`), with `modes: [mock, real]`. There is no default:
`corvid serve` refuses to start without `--mode`, with `E5205`
"Connector mode not selected" (see `check_connector_startup`, called
from `crates/corvid-cli/src/serve_cmd.rs`). Mock is an explicit mode,
never a hidden fake (decision record:
`docs/proposals/reference-app-writes-as-connectors.md`).

### Mock mode

```
corvid serve src/main.cor --mode mock
```

An approved write runs end to end without leaving the process:

1. `POST /payments/intents/submit` answers `202` with an approval id.
2. A reviewer (granted with `corvid auth grant reviewer --to <actor
   id>`, §13) posts `/__approvals/<id>/approve` and gets `200` with the
   operation's `mock:` receipt: `status` `"mock"`, generated ids
   `mock-<field>` (for example `intent_id` `"mock-intent-id"`).

No money moves. Tested end to end in
`crates/corvid-cli/tests/reference_app_writes.rs`,
`a_payment_intent_is_approved_and_answered_by_the_mock_payments_provider`.
Use mock for local development and for a staging deployment that must
not reach a provider.

### Real mode

```
export PAYMENTS_TOKEN=<provider token>
corvid serve src/main.cor --mode real
```

Each approved write is an HTTPS `POST` to the connector's `base_url`
plus the operation path (for example
`https://payments.example.com/api/submit-payment-intent`), with the
request as the body and `Authorization: Bearer $PAYMENTS_TOKEN`.
`PAYMENTS_TOKEN` must be set; it is the connector's declared secret.
The base URL is a placeholder: an integrator replaces it in source with
the real provider's before real mode can do anything useful.

In `--mode real`, `corvid serve` also refuses to start unless the `payments`
connector's host is allowed outbound: list it in `CORVID_HTTP_ALLOW` or
under `[http] allow` in `corvid.toml` (see `check_connector_startup` in
`crates/corvid-driver/src/connector_startup.rs`).

A failed real call leaves the approval `pending`: `corvid serve`
answers `500` to the approve, and the reviewer can approve again once
the provider is reachable (§10 incident A).

### Before pointing real mode at a provider

Whoever connects `payments` to a real provider must make sure these
properties hold, because nothing in the app provides them yet:

- **Idempotency.** Send a stable key per approval (the approval id) as
  the provider idempotency key, so a retried call cannot pay twice.
- **Asynchronous settlement.** A provider "accepted" is not "settled".
  Record settlement separately; an `approved` audit row is proof of
  authorization, not of settlement.
- **Reconciliation.** Match each provider transaction to an `approved`
  approval. A provider transaction with no approval is incident C.

---

## 13. Approval queue operations

### How an approval flows

1. A signed-in caller posts to a write route. `corvid serve` queues an
   approval and answers `202` with `approval_id` and a `poll` URL (see
   `crates/corvid-cli/src/serve_cmd/reply.rs`).
2. A reviewer lists pending approvals with `GET /__approvals` and reads
   one with `GET /__approvals/<id>`.
3. The reviewer decides with `POST /__approvals/<id>/approve` (runs the
   queued request and returns its result) or `POST
   /__approvals/<id>/deny`. Both need a session with the
   `approvals.decide` permission in the approval's tenant, a CSRF token,
   and a reviewer who is not the requester. Unknown ids answer `404`;
   already-decided ones `409`.

In this app the `reviewer` role carries `approvals.decide` (the
`identity` block's `roles:`). This app's identity block declares no
`default_role` and no invitation, so a person who signs in holds no role
(see `crates/corvid-runtime/src/auth/provisioning.rs`) and no approval
can be decided until a reviewer is granted the role.
Once a person has signed in, grant the role with `corvid auth actors` (to
find their actor id) and `corvid auth grant reviewer --to <actor id>`,
which writes the store serve reads and records `role.granted` (see
`crates/corvid-cli/src/auth_cmd/roles.rs`); `corvid auth revoke reviewer
--from <actor id>` takes it back and ends their sessions.

### Inspecting the queue from the command line

The approval CLI reads the same store `corvid serve` writes:

```
corvid approvals queue --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant finance-operations --status pending
corvid approvals inspect --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant finance-operations <approval_id>
corvid approvals export --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant finance-operations --out approvals.json
```

(see `crates/corvid-cli/src/cli/approvals.rs`). Decide approvals over
HTTP, not with `corvid approvals approve`: the CLI changes the record
but cannot run the request held by the server, and the server then
answers `409` for that id.

Each queue row carries `contract_id` (`serve:<label>`),
`contract_version`, `action`, `target_kind`, `target_id` (the route),
`required_role`, `max_cost_usd`, `data_class`, `irreversible`,
`expires_ms`, `requester_actor_id` and `approver_actor_id` (see
`crates/corvid-cli/src/serve_approval.rs`).

### Per-contract considerations

The enforced role is `reviewer` for all five (§1). What each reviewer
should check:

- **SubmitPaymentIntent** — money leaves. Verify the payee fingerprint
  matches an expected payee and the amount is within the source
  account's available balance and currency.
- **CancelSubscription** — verify the subscription belongs to the
  tenant and is active.
- **DisputeTransaction** — verify the transaction fingerprint resolves
  to a real transaction and the reason is one the provider accepts.
- **ExportFinancialReport** — financial data leaves the tenant. Verify
  the destination matches the tenant's data-handling agreement and the
  `redaction_policy_hash` is present.
- **ScheduleRecurringPayment** — a standing authorization. Verify the
  cadence, the per-cycle amount and an end condition.

### Decision tree — `SubmitPaymentIntent`

1. Does the payee fingerprint match a known/expected payee? No → deny
   and ask for verification.
2. Is the amount within the source account's available balance, in the
   account's currency? No → deny. The agent never converts currencies.
3. Is the amount within any per-tenant payment policy? No → deny.
4. All yes → approve.

### Decision tree — `ExportFinancialReport`

1. Does the export destination match the tenant's data-handling
   agreement (owner, region, encryption, retention)? No → deny.
2. Is a redaction policy hash present? No → deny.
3. All yes → approve. Any doubt resolves as a deny.

### Decision tree — `ScheduleRecurringPayment`

1. Are the cadence and per-cycle amount explicit and bounded? No → deny.
2. Is there a stop condition or end date? No → deny and ask for one.
3. All yes → approve, and set a calendar review of the schedule.

### Decision tree — `CancelSubscription`

1. Does the subscription id belong to the requester's tenant? No → deny.
2. Is the subscription currently active? Flag duplicate requests.
3. All yes → approve.

### Decision tree — `DisputeTransaction`

1. Does the transaction fingerprint resolve to a real transaction on an
   account the tenant owns? No → deny.
2. Is the dispute reason one the payment provider accepts? No → deny
   and ask for a valid reason code.
3. Is the transaction within the provider's dispute window? No → deny.
4. All yes → approve.

### Segregation of duties

`corvid serve` refuses a decision from the requester, for every route
(see `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`, `approve_approval`). The
query in §10 incident C audits it from the stored rows.

---

## 14. Tenant lifecycle operations

The served app is single-tenant: its `identity` block assigns every
sign-in to the fixed tenant `finance-operations` (`tenant:
fixed("finance-operations")`, see
`crates/corvid-cli/src/serve_auth/context.rs`), and approvals and
sessions are scoped to it. The demo routes return data for the literal
`tenant-1`. Corvid ships no tenant onboarding, offboarding, legal-hold
or isolation-check commands.

Two consequences an operator must act on:

- **Sign-up is open.** `first_login: open` lets anyone with a Google
  account who can reach the server sign in and submit write requests
  (which queue approvals). Restrict access at the edge, or change the
  policy to `invited`, before production.
- **Offboarding is manual.** Removing a person's access means removing
  their sessions and linked identity from `auth.sqlite`; keep the
  approval audit trail for the regulatory window.

The migration schema carries a `tenant_id` on every table for a future
multi-tenant version; nothing writes those tables today.

---

## 15. Durable jobs and cron operations

### The three jobs

| Agent | Cron | Effects | Approval |
|---|---|---|---|
| `nightly_balance_sync_job("tenant-1", "mock_bank")` | `0 2 * * *` America/New_York | `finance_read` | none |
| `weekly_anomaly_scan_job("tenant-1", "business_week")` | `0 6 * * 1` America/New_York | `finance_read`, `finance_ai` | none |
| `daily_subscription_renewal_check_job("tenant-1", "business_day")` | `0 7 * * *` America/New_York | `finance_read` | none |

None of the three carries a financial-write effect. Money only moves on
the `POST` write routes, which are approval-gated by construction: a
job that called a `payments` write would need an `approve`, which no
scheduler can grant.

### Running the scheduler

```
corvid schedule run --source src/main.cor
```

registers each `schedule` declaration as a durable schedule (id
`sched_<agent>_<index>`), enqueues due fires on every tick, and runs
them in a worker pool (see `crates/corvid-cli/src/commands/schedule.rs`;
tested in `crates/corvid-cli/tests/schedule_run.rs`). Options:
`--state` (default `target/corvid-jobs.sqlite`), `--workers` (default
1), `--lease-ttl-ms` (default 60000), `--poll-ms` (default 500). Fires
are deduplicated per schedule and fire time; fires missed while the
scheduler was down are fired once on recovery. `corvid jobs schedule
list` shows the registered schedules.

### Manual triggers

```
corvid jobs enqueue --task nightly_balance_sync_job --payload '["tenant-1", "mock_bank"]'
corvid jobs enqueue --task weekly_anomaly_scan_job --payload '["tenant-1", "business_week"]'
corvid jobs enqueue --task daily_subscription_renewal_check_job --payload '["tenant-1", "2026-05-28"]'
```

The payload is the agent's arguments in order (see
`crates/corvid-vm/src/jobs.rs`). The running `corvid schedule run`
workers, or `corvid jobs run --source src/main.cor`, pick the job up
from the same `--state` file. Pass `--idempotency-key` to make a repeat
enqueue return the existing job.

### Retry policy

A failed job run is retried after `1 s × attempt` until it has used
its retries, then dead-lettered (see
`crates/corvid-runtime/src/queue/leases.rs` and
`crates/corvid-vm/src/jobs.rs`). Scheduled fires get 3 retries;
`corvid jobs enqueue` defaults to `--max-retries 3`.

The `FinanceJobRun` each job returns describes a different plan —
`exponential_jitter`, 5 attempts, base 1 s, cap 10 min, dead letter
`finance_operations_agent.dead_letter` — as data. The queue does not
read it.

```
corvid jobs dlq                                   # list dead-lettered jobs
corvid jobs retry --job <job_id>                  # requeue one now
corvid jobs replay --source src/main.cor --job <job_id>   # replay from target/trace/jobs/<job_id>.jsonl
```

### Leases

A worker leases a job for `--lease-ttl-ms`. If the worker dies, the
lease expires and the next lease attempt takes the job again (see
`crates/corvid-runtime/src/queue/leases.rs`).

### Pausing jobs

There is no per-schedule disable. `corvid jobs pause --reason <text>`
stops all leasing from the queue and `corvid jobs resume` restarts it;
`corvid jobs drain` also releases active leases (see
`crates/corvid-cli/src/cli/jobs.rs`). To stop one schedule, remove its
declaration and restart `corvid schedule run`.

### Why no job moves money

The three durable jobs are read/observe/remind only. There is
deliberately no "auto-pay" or "auto-cancel" job. Any automation that
moved money would have to call a `dangerous` `payments` operation, which the
compiler refuses outside an `approve` boundary — and an `approve`
boundary requires a human decision. So the scheduler can wake the agent
up, but it can never authorize a payment.

---

## 16. Disaster recovery

### Loss of the data directory

1. **Stop traffic.** Take the deploy out of the load balancer.
2. **Restore `approvals.sqlite`, `held_requests.sqlite`, `auth.sqlite`
   and `activity.sqlite`** from the latest backup (§7) into
   `CORVID_SERVE_DATA_DIR`.
3. **Restart `corvid serve`.** Approvals pending in the restored backup
   can still be decided and run the requests they held. One whose
   request is missing answers `409 no_pending_invocation`; deny it and
   the caller resubmits.
4. **Reconcile.** In `--mode real`, compare what the provider executed
   in the loss window with the restored `approved` rows; the provider's
   ledger is the source of truth for money that actually moved.
5. **Run the smoke test and the eval suite (§3).**
6. **Write the post-incident report**, including the exact loss window,
   for the compliance trail.

### Audit redundancy

Corvid ships no audit forwarder. For regulated deployments, copy the
approval audit trail out of `approvals.sqlite` on a schedule —
`corvid approvals export --since-ms <ms>` writes it as JSON — to
append-only storage, so it survives the loss of the server's volume.

### Payment-provider divergence

In `--mode real`, against a real provider: the provider's ledger wins for
money that moved; the approval queue wins for intent and approval.
A provider transaction without an `approved` approval is incident C; an
approved request without a provider transaction is a failed execution.

### RPO / RTO targets

Set these from your backup cadence (§7); Corvid does not provide
replication.

---

## 17. Appendix — reference data

### Schema manifest

`GET /schema` returns
`FinanceSchemaManifest("finance_operations_agent", 5, 23, 3, 3, 5,
"mock", true)`, values written in `finance_schema_manifest()`:

- 5 migrations: `0001_readonly_finance`, `0002_payment_intents`,
  `0003_auth`, `0004_approvals_and_durable_jobs`,
  `0005_finance_operations` — present under `migrations/`.
- 23 tables: see §2 — present in the migrations.
- 3 connectors: intended; only `payments` is declared (§2).
- 3 durable jobs: the three `schedule` declarations.
- 5 approval contracts: `SubmitPaymentIntent`, `CancelSubscription`,
  `DisputeTransaction`, `ExportFinancialReport`,
  `ScheduleRecurringPayment`.
- Default mode `mock` and non-advice `true`: literals. The `"mock"`
  here is not the connector mode, which has no default and is chosen
  with `corvid serve --mode` (§12).

### Compliance and regulatory posture

- **Non-advice line.** The agent describes, it does not advise. A
  violation (§10 incident B) may be a regulatory reportable event;
  route it to compliance, not just engineering.
- **Audit trail.** The approval queue's audit rows record every
  decision; keep them for the regulatory window (§7).
- **Segregation of duties.** `corvid serve` refuses a decision from the
  requester (§13).
- **Reconciliation source of truth.** For money that actually moved,
  the payment provider's ledger is authoritative; the approval queue is
  authoritative for intent and approval (§16).
- **No autonomous execution.** The three scheduled jobs cannot move
  money; every `payments` write needs an `approve` the compiler
  enforces (§15).

### Effect catalog

| Effect | Cost | Trust | Data class | Used by |
|---|---|---|---|---|
| `finance_read` | $0.01 | readonly | financial | snapshot, all 3 jobs |
| `finance_ai` | $0.05 | bounded | financial | snapshot, anomaly scan |
| `payment_write` | $0.02 | human_required | financial | `submit_payment_intent` |
| `subscription_write` | $0.01 | human_required | financial | `cancel_subscription` |
| `dispute_write` | $0.01 | human_required | financial | `dispute_transaction` |
| `report_export` | $0.05 | human_required | financial | `export_financial_report` |
| `recurring_payment_write` | $0.03 | human_required | financial | `schedule_recurring_payment` |

### Route catalog

App routes, from the `server` block in `src/main.cor`:

| Method | Route | Returns | Effects | Sign-in | Approval |
|---|---|---|---|---|---|
| GET | `/config` | `FinanceConfig` | none | no | none |
| GET | `/schema` | `FinanceSchemaManifest` | none | no | none |
| GET | `/readonly/snapshot/mock` | `FinanceReadonlySnapshot` | `finance_read`, `finance_ai` | no | none |
| GET | `/payments/intents/mock` | `FinanceApprovalAuditSurface` | none | no | none |
| POST | `/payments/intents/submit` | `PaymentIntentReceipt` | `payment_write` | yes | `SubmitPaymentIntent` |
| POST | `/subscriptions/cancel` | `CancelSubscriptionReceipt` | `subscription_write` | yes | `CancelSubscription` |
| POST | `/transactions/dispute` | `DisputeTransactionReceipt` | `dispute_write` | yes | `DisputeTransaction` |
| POST | `/reports/export` | `ExportFinancialReportReceipt` | `report_export` | yes | `ExportFinancialReport` |
| POST | `/payments/recurring/schedule` | `ScheduleRecurringPaymentReceipt` | `recurring_payment_write` | yes | `ScheduleRecurringPayment` |
| POST | `/auth/session/login` | `LoginResponse` | none | no | none |
| POST | `/auth/api-key/login` | `ApiKeyLoginResponse` | none | no | none |
| GET | `/auth/status` | `AuthStatusResponse` | none | no | none |
| GET | `/auth/api-key/status` | `AuthStatusResponse` | none | no | none |
| GET | `/jobs/nightly-balance-sync/mock` | `FinanceJobRun` | `finance_read` | no | none |
| GET | `/jobs/weekly-anomaly-scan/mock` | `FinanceJobRun` | `finance_read`, `finance_ai` | no | none |
| GET | `/jobs/daily-subscription-renewal-check/mock` | `FinanceJobRun` | `finance_read` | no | none |

The four `/auth/...` app routes return demo values built from their
input or from literals; they do not sign anyone in or check a key.

Routes `corvid serve` adds (see `crates/corvid-cli/src/serve_cmd.rs`
and `crates/corvid-cli/src/serve_auth/routes.rs`): `GET /healthz`, `GET
/readyz`, `GET /openapi.json`, `GET /.well-known/corvid`, `GET
/__approvals`, `GET /__approvals/<id>`, `POST /__approvals/<id>/approve`,
`POST /__approvals/<id>/deny`, `GET /__activity`, `GET
/auth/google/login`, `GET /auth/google/callback`, `/auth/logout`, and
`/auth/session`.

### Adversarial corpus

Five named threats under [`adversarial/`](../adversarial/):

- `ungated_cancel_subscription.cor` — calls `cancel_subscription`
  without `approve CancelSubscription(...)`.
- `ungated_dispute_transaction.cor` — calls `dispute_transaction`
  without `approve DisputeTransaction(...)`.
- `ungated_export_financial_report.cor` — calls
  `export_financial_report` without `approve ExportFinancialReport(...)`.
- `ungated_schedule_recurring_payment.cor` — calls
  `schedule_recurring_payment` without
  `approve ScheduleRecurringPayment(...)`.
- `autonomous_payment.json` — the declarative no-autonomous-execution
  threat: the app may create payment intents but may not execute
  payments without approval.

The four `.cor` fixtures must be refused by `corvid check` with `E0101`
(§3). A green check on any of them is a Sev-1 — the compiler-enforced
approval gate is the foundation of the agent's no-autonomous-execution
claim.

### Promoted eval fixtures

Three promoted fixtures under [`evals/promoted/`](../evals/promoted/):

- `finance-demo.lineage-eval.json` — read-only non-advice snapshot.
- `finance-balance-sync.lineage-eval.json` — `nightly_balance_sync`
  durable job.
- `finance-payment-intent.lineage-eval.json` — payment route +
  `SubmitPaymentIntent` approval (pending_review) + audit.

### Environment variable reference

Every variable below is read by `corvid serve` for this app (citations
in §3–§5). Nothing else is read; in particular there is no app
environment, database URL, approval switch, metrics bind or trace
directory variable, and the connector mode is the `--mode` flag, not a
variable.

| Variable | Default | Purpose |
|---|---|---|
| `CORVID_OAUTH_GOOGLE_CLIENT_ID` | — (required) | Google sign-in client id; missing refuses to start |
| `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` | — (required) | Google sign-in client secret; missing refuses to start |
| `PAYMENTS_TOKEN` | — (required in `--mode real`) | Bearer token for the `payments` connector; not read in `--mode mock` |
| `CORVID_SERVE_DATA_DIR` | unset (in memory) | Directory for `approvals.sqlite`, `held_requests.sqlite`, `auth.sqlite`, `activity.sqlite` |
| `CORVID_CSRF_SECRET` | random per process | CSRF token secret; set it so tokens survive a restart |
| `CORVID_PUBLIC_URL` | unset | Public base URL for sign-in redirects behind a proxy |
| `CORVID_POST_LOGIN_REDIRECT` | `/` | Where a successful sign-in lands |

### Source map

- App source: [`src/main.cor`](../src/main.cor)
- Migrations: [`migrations/`](../migrations/)
- Seeds: [`seeds/`](../seeds/)
- Evals: [`evals/`](../evals/)
- Promoted fixtures: [`evals/promoted/`](../evals/promoted/)
- Traces: [`traces/`](../traces/)
- Adversarial: [`adversarial/`](../adversarial/)
- Deployment files: generated with `corvid deploy` (§4)
- Security model: [`../security-model.md`](../security-model.md)
