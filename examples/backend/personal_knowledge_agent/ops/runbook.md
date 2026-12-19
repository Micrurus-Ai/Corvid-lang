# Personal Knowledge Agent — Operator Runbook

This runbook covers running the Personal Knowledge Agent (PKA) backend in
development, staging and production. The PKA is a reference Corvid
application. Its routes return typed, provenance-carrying answers built from
fixed mock values, and every external write (chat post, email send,
knowledge-base publish, corpus export, cross-tenant index share) sits behind
a compile-time `approve` boundary and a runtime approval queue.

Every procedure below names the code or test that makes it true. Where the
app or the runtime does not do something yet, the runbook says so and says
what the operator must supply instead. Read §1 "What it does today" first:
much of the app's data model (18 tables, three jobs, five approval
contracts) is declared and typed, but the routes and jobs return fixed mock
values and nothing in [`src/main.cor`](../src/main.cor) reads or writes the
database.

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

### What it does today

- **Read routes.** `GET /ingest/mock`, `/search/mock`, `/answer/mock` and
  `/feedback/eval/mock` return a `KnowledgeIngestionResult`,
  `KnowledgeSearchHit`, `KnowledgeAnswer` and `KnowledgeFeedbackEval` built
  from literal values in `src/main.cor` (source `notes/strategy.md`,
  provenance ID `files:notes:notes/strategy.md:0:512`). They do not read
  files, embed text or query a database.
- **Three schedules.** `src/main.cor` declares three `schedule` lines. They
  fire only under `corvid schedule run` (see §15), never under
  `corvid serve`. Each target agent returns a typed `KnowledgeJobRun` that
  *describes* the job (kind, queue, retry plan, budget, replay key); it does
  not rescan, embed or audit anything yet.
- **Five approval-gated routes.** Each `POST /actions/*` route requires a
  signed-in caller and carries an `@approval(...)` policy; its body reaches
  an `approve <Label>(req)` before calling a `dangerous` operation of the
  `knowledge_hub` connector. `corvid serve` answers such a call with `202`
  and a queued approval (see §13). What an approved call does depends on the
  connector mode the operator names at start (§12): in `mock` mode it
  returns the operation's mock receipt (`status` `"mock"`) and nothing
  leaves the app; in `real` mode it is an HTTPS `POST` to the connector's
  base URL. Approving a chat share end to end in `mock` mode is tested in
  `crates/corvid-cli/tests/reference_app_writes.rs`
  (`a_shared_answer_is_approved_and_answered_by_the_mock_knowledge_hub`).

The schedules (all `America/New_York`):

- `nightly_reindex_job("tenant-1", "notes")` — cron `0 2 * * *`.
- `weekly_feedback_batch_job("tenant-1", "business_week")` — cron `0 6 * * 1`.
- `daily_provenance_audit_job("tenant-1", "business_day")` — cron `0 3 * * *`.

The five approval contracts. Two sets of numbers exist and they differ:
the `@approval` on each route is what `corvid serve` enforces; the
`*_approval_contract` agents return an `ApprovalContractRef` record whose
role and cost ceiling are data the app reports, not a policy the runtime
applies.

| Approval label | Connector operation | Effect | Route | Enforced `@approval` role / max cost | Reported contract role / ceiling |
|---|---|---|---|---|---|
| `ShareAnswerToChat` | `share_answer_to_chat` | `chat_share` | `POST /actions/share/chat` | `reviewer` / $5.00 | Reviewer / $0.05 |
| `ShareAnswerViaEmail` | `share_answer_via_email` | `email_share` | `POST /actions/share/email` | `reviewer` / $5.00 | Reviewer / $0.05 |
| `PublishAuthoritativeAnswer` | `publish_authoritative_answer` | `kb_publish` | `POST /actions/publish/authoritative` | `reviewer` / $10.00 | Reviewer / $0.10 |
| `ExportTenantCorpus` | `export_tenant_corpus` | `corpus_export` | `POST /actions/export/corpus` | `reviewer` / $25.00 | Admin / $0.25 |
| `CrossTenantIndexShare` | `cross_tenant_index_share` | `cross_tenant_share` | `POST /actions/share/cross-tenant` | `reviewer` / $25.00 | Admin / $0.25 |

Every `@approval` declares `expires_ms: 900000` (15 minutes) and
`irreversible: true`. There is no co-signature step: one reviewer decides
each approval.

### What the Personal Knowledge Agent does not do

- Call a `dangerous` operation without an `approve` boundary. The compiler rejects
  such a call with `E0101` (`UnapprovedDangerousCall`, see
  `docs/reference/errors.md`); the five fixtures in
  [`adversarial/`](../adversarial/) each show one.
- Talk to any provider in `mock` mode. The program declares one
  `connector`, `knowledge_hub`, used only by the five approved writes, and
  calls no model. In `mock` mode the only outbound call `corvid serve` makes
  for it is the Google sign-in exchange; in `real` mode an approved write
  also posts to the connector's base URL (§12).
- Commit raw document text. Fixtures carry hashes, fingerprints and
  provenance IDs only (tested in `crates/corvid-cli/tests/reference_apps.rs`,
  which checks the mocks and `traces/demo.lineage.jsonl`).
- Decide what is "authoritative". `PublishAuthoritativeAnswer` asks a human
  reviewer; nothing auto-promotes.

### Service-level objectives

Corvid ships no SLO measurement for this app: `corvid serve` exposes no
latency or availability metrics (see §9). Set objectives in your own
monitoring, measured from the access log or your edge proxy.

---

## 2. Architecture map

### Process layout

```
+-----------------------------+      +------------------------------+
| corvid serve src/main.cor   |      | corvid schedule run          |
|   --mode mock|real          |      |   --source src/main.cor      |
|  HTTP routes, /auth/*,      |      |                              |
|  /__approvals, /openapi.json|      |  cron ticks + worker pool    |
+-----------------------------+      +------------------------------+
        |                                        |
        v                                        v
  CORVID_SERVE_DATA_DIR                 target/corvid-jobs.sqlite
  (approvals.sqlite,                    (durable job queue,
   held_requests.sqlite,                 schedules, dead letters)
   activity.sqlite, auth.sqlite)

  corvid migrate up --database <file>  ->  app tables (18), not read by the program
```

- `corvid serve` serves the routes, sign-in and approval queue. With
  `CORVID_SERVE_DATA_DIR` set, each request waiting for its approval
  (agent and arguments) is held in `held_requests.sqlite` beside the
  queue, so an approval decided after a restart still runs it. Without
  the variable its approvals, held requests, sessions and activity are in
  memory and lost on restart (see `crates/corvid-cli/src/serve_cmd.rs`,
  `serve_data_dir`, and `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
- `corvid schedule run` registers the three schedules in its SQLite queue
  file and runs due jobs (see `crates/corvid-cli/src/commands/schedule.rs`).
- The 18 app tables are created by `corvid migrate up` (§6). The program has
  no `database` block, so no route or job touches them.

The deployment files run `corvid serve` from a container image, not a
binary built with `corvid build --target=server` (tested in
`crates/corvid-cli/tests/deploy_manifests.rs`).

### Data classes

Each effect in `src/main.cor` declares a cost, a trust level and a data
class:

- `data: private` — `files_read`, `local_embed`, `index_write` (trust
  `local`) and `knowledge_llm` (trust `bounded`).
- `data: external` — `chat_share`, `email_share`, `kb_publish`,
  `corpus_export`, `cross_tenant_share` (trust `human_required`).

### Storage surfaces

- **App database** (5 migrations, 18 tables; counted from
  [`migrations/`](../migrations/)):
  - `0001_sources.sql` — `knowledge_sources`, `knowledge_documents`.
  - `0002_chunks_embeddings.sql` — `knowledge_chunks`, `knowledge_embeddings`.
  - `0003_jobs_feedback.sql` — `knowledge_ingestion_jobs`, `knowledge_feedback`.
  - `0004_auth.sql` — `tenants`, `users`, `roles`, `user_roles`, `sessions`,
    `api_keys`, `permissions`.
  - `0005_approvals_and_durable_jobs.sql` — `approvals`, `audit_events`,
    `queue_jobs`, `queue_job_checkpoints`, `trace_lineage`.

  These tables are a schema the app does not yet use. The runtime keeps its
  own approvals, sessions and job queue in the files above, not in these
  tables.
- **Index and object storage**: none. The app has no vector index and stores
  no document bytes.

### Connector layout

The program declares one `connector`, `knowledge_hub` (base URL
`https://knowledge.example.com/api`, bearer token from the secret
`KNOWLEDGE_HUB_TOKEN`, modes `mock` and `real`). Its five `dangerous`
operations are the five approved writes, each a `POST` with the request as
its body. The schema manifest's "3 connectors" is a literal in
`knowledge_schema_manifest()`, not a count of declared connectors. See §12.

---

## 3. Setup — local development

### Prerequisites

- The Corvid toolchain (`corvid --version`).
- Google OAuth client credentials. `corvid serve` refuses to start without
  them because `src/main.cor` declares `identity knowledge_users` with
  `provider google` (see `crates/corvid-cli/src/serve_auth/provider.rs`,
  `read_credentials`). Any non-empty values let the server start locally;
  real sign-in needs a real Google client.
- A SQLite client (for example `sqlite3`) to load the seed file; Corvid has
  no seed command.

### First-time local boot

```
# from the repo root
cd examples/backend/personal_knowledge_agent
corvid check src/main.cor
corvid migrate up --dir migrations --database target/pka.sqlite --state target/pka-migrations.json
sqlite3 target/pka.sqlite < seeds/demo.sql
export CORVID_OAUTH_GOOGLE_CLIENT_ID=<client id>
export CORVID_OAUTH_GOOGLE_CLIENT_SECRET=<client secret>
export CORVID_SERVE_DATA_DIR=target/serve-data   # optional: keep approvals, held requests and sessions across restarts
corvid serve src/main.cor --mode mock --listen 127.0.0.1:8086
```

`--mode` is required: without it `corvid serve` refuses to start with
E5205 "Connector mode not selected" (§12). Use `mock` locally; approved
writes then return mock receipts and nothing leaves the app.

`corvid serve` prints every route on start, followed by its built-in routes
(`/__approvals`, `/.well-known/corvid`, `/openapi.json`, `/auth/*`).
`GET /config` returns the literal
`KnowledgeConfig("personal_knowledge_agent", "mock", "sqlite+local_index",
true, "target/traces")`; these values are constants in
`knowledge_config()`, not read from the environment.

The migrate and seed steps are optional for serving: nothing the server
runs reads that database. Applying all five migrations and the seed file to
a fresh SQLite database is tested in
`crates/corvid-cli/tests/reference_apps.rs`.

### Smoke test the local boot

In a second shell:

```
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8086/healthz
curl -s http://127.0.0.1:8086/schema | jq
curl -s http://127.0.0.1:8086/ingest/mock | jq '.provenance_preserved'
curl -s http://127.0.0.1:8086/search/mock | jq '.grounded'
curl -s http://127.0.0.1:8086/answer/mock | jq '.grounded, .citation_count'
curl -s http://127.0.0.1:8086/feedback/eval/mock | jq '.accepted, .promoted_to_eval'
curl -s http://127.0.0.1:8086/jobs/nightly-reindex/mock | jq '.contract.job_kind'
curl -s http://127.0.0.1:8086/jobs/daily-provenance-audit/mock | jq '.contract.job_kind'
```

Expected: `200`, the manifest, `true`, `true`, `true` and `1`, `true` and
`true`, `"nightly_reindex"`, `"daily_provenance_audit"`. Serving `/schema`
for this app is tested in `crates/corvid-cli/tests/serve_smoke.rs`
(`reference_apps_serve_their_schema_route`). `/healthz` and `/readyz`
answer `200` once the listener is bound; they check nothing else (see
`crates/corvid-cli/src/serve_cmd.rs`).

### Run the typed eval suite

```
corvid eval evals/search_answer_eval.cor
```

It must exit 0 and print `values: 11/11 passed` (tested in
`crates/corvid-cli/tests/reference_apps.rs`). The eleven assertions check
the maturity bar: the schema manifest counts, five distinct approval
contracts with bounded ceilings and reviewer-or-admin roles, the three
schedules' time zone, bounded job contracts with replay keys, the `mock`
default mode and a grounded answer. The suite does not import
`src/main.cor`; it restates the expected shapes.

### Promote a trace to an eval fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

This writes `<trace_id>.lineage-eval.json` with schema
`corvid.eval.lineage_fixture.v1`, redacted by the production redaction
policy (see `crates/corvid-cli/src/eval_cmd/promote.rs`). Without
`--promote-out` it writes to `target/eval/lineage`.

---

## 4. Setup — staging and production deployment

### Topology

- **Edge** — TLS termination, rate limits and request IDs come from your
  proxy or load balancer (`nginx`, `envoy`, a cloud L7 balancer). Corvid
  does not bundle one.
- **App** — **one** `corvid serve src/main.cor --mode mock|real`
  replica. Approvals, the requests they hold, sessions and activity live
  in `CORVID_SERVE_DATA_DIR` as SQLite files on one host, so a replica on
  another host does not see them. On that host, an approval decided after
  a restart or deploy still runs the request it held (tested in
  `crates/corvid-cli/tests/serve_held_requests.rs`,
  `an_approval_decided_after_a_restart_runs_the_request_it_held`).
- **Scheduler** — one `corvid schedule run --source src/main.cor` process
  (§15). Its queue is a local SQLite file; there is no cross-replica lock.
- **Data** — the files above. There is no database server, object store or
  vector index to provision for this app.
- **Knowledge hub** — in `real` mode only, the HTTPS service the
  `knowledge_hub` connector posts approved writes to. The declared base URL
  `https://knowledge.example.com/api` is a placeholder; an integrator
  replaces it in `src/main.cor` with the real service's URL.

### Deployment files

The deployment files come from the program, so they always match what it
reads. Generate them where you deploy from:

```
corvid deploy compose examples/backend/personal_knowledge_agent --connector-mode real --out deploy/compose   # docker-compose.yml, Dockerfile, .env.example
corvid deploy paas examples/backend/personal_knowledge_agent --connector-mode real --out deploy/paas         # fly.toml, render.yaml, secrets.example
corvid deploy k8s examples/backend/personal_knowledge_agent --connector-mode real --out deploy/k8s           # deployment.yaml
```

`--connector-mode mock|real` is required for this program, because it
declares the `knowledge_hub` connector; `corvid deploy compose`, `paas`,
`k8s` and `package` refuse to write files without it, and the mode reaches
the generated `corvid serve` command. Use `mock` for a staging deploy whose
writes must not leave the app.

Each file set names every variable and secret the program reads in that
mode, and nothing else (tested in `crates/corvid-cli/tests/deploy_manifests.rs`
and `crates/corvid-cli/src/deploy_cmd/tests.rs`). For this program those are
`CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`, from
its `identity` block (see `crates/corvid-driver/src/program_requirements.rs`),
plus `KNOWLEDGE_HUB_TOKEN` with `--connector-mode real` only (see
`crates/corvid-cli/src/deploy_cmd/needs.rs`). Set them in the platform's
secret store before the first deploy. The generated health checks
use `/healthz` and `/readyz`. The generated files do not start the scheduler;
run `corvid schedule run` as its own process if you want the schedules.

- Fly.io: `fly deploy --config deploy/paas/fly.toml`, or `corvid ship --to fly`
  to build and deploy in one step.
- Kubernetes: `kubectl apply -f deploy/k8s/deployment.yaml`.
- Docker Compose: `docker compose -f deploy/compose/docker-compose.yml up -d`.

### Boot sequence

`corvid serve` starts in this order, and any failure before the listener
binds exits with status 1 and a message naming the problem (see
`cmd_serve` in `crates/corvid-cli/src/serve_cmd.rs`):

1. Compile `src/main.cor`. A compile error is printed and the process exits.
2. Check contract closure: every route the contract advertises must be
   executable by the interpreter, or the server refuses to start (E5204).
3. Read `CORVID_SERVE_DATA_DIR`. If set, create the directory; failure to
   create it exits.
4. Build the sign-in surface from the `identity` block. A missing
   `CORVID_OAUTH_GOOGLE_CLIENT_ID` or `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`
   exits with `missing OAuth client id for provider google` (or secret).
5. Parse `--listen`. Open the approval queue and activity store, durable in
   the data directory or in memory.
6. Check the connector mode (`check_connector_startup`). Without `--mode`
   the server exits with E5205 "Connector mode not selected"; there is no
   default.
7. Build the Application Contract and OpenAPI document; a failure here is
   fatal.
8. Open the held-request store, durable in the data directory
   (`held_requests.sqlite`) or in memory. With a data directory, an
   approval-gated route or action whose parameter cannot be stored
   faithfully (a `Secret` or an upload) exits, naming it; this app has
   none (see `unholdable_entry_points` in
   `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
9. Bind the listener and print the route table.

`corvid serve` does not connect to a database, run migrations, retry a
connection, start an exporter or a metrics endpoint, or start the
scheduler. It does not validate other `CORVID_*` variables at start.

---

## 5. Secrets management

### Inventory

What `corvid serve` reads for this program:

- **`CORVID_OAUTH_GOOGLE_CLIENT_ID` / `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`** —
  required; the server refuses to start without them (see
  `crates/corvid-cli/src/serve_auth/provider.rs`).
- **`CORVID_CSRF_SECRET`** — optional. When unset, each process generates a
  random 32-byte secret, so CSRF tokens do not survive a restart and differ
  between replicas. Set it for any deployment with more than one replica or
  with restarts during user sessions (see
  `crates/corvid-cli/src/serve_auth/context.rs`, `random_csrf_secret`).
- **`CORVID_SERVE_DATA_DIR`** — not a secret, but the directory holds
  sessions (`auth.sqlite`), the approval queue (`approvals.sqlite`) and
  the arguments of requests waiting for approval (`held_requests.sqlite`).
  Restrict its permissions and back it up (§7).
- **`KNOWLEDGE_HUB_TOKEN`** — required in `--mode real` only; the
  `knowledge_hub` connector sends it as `Authorization: Bearer <token>` on
  each approved write (declared as `auth: bearer(secret("KNOWLEDGE_HUB_TOKEN"))`
  in `src/main.cor`). Not read in `--mode mock`.

The app reads no database credentials (it declares no `database`) and no
object-storage credentials.

### Where to store them

- **Production:** the platform's secret store (Vault, a cloud secret
  manager, a Kubernetes Secret). Never in files committed to git.
- **Staging:** the same, in a separate namespace from production.
- **Local:** a developer-private, gitignored env file.

### Rotation

- **Google OAuth client secret** — rotate in the Google Cloud console,
  update the secret, restart the server. Existing sessions stay valid; only
  new sign-ins use the new secret.
- **`KNOWLEDGE_HUB_TOKEN`** — issue a new token at the knowledge hub,
  update the secret, restart the server.
- **`CORVID_CSRF_SECRET`** — changing it invalidates outstanding CSRF
  tokens, so state-changing requests fail with `403` until the page fetches
  a fresh token. Rotate during low traffic.

### What never gets logged

- The program sets `traces: none`, so `corvid serve` records no request
  traces for it (see `crates/corvid-cli/src/serve_cmd/request_traces.rs`).
- Committed fixtures hold fingerprints and provenance IDs, never document
  text (tested in `crates/corvid-cli/tests/reference_apps.rs`).
- With `--access-log`, each request writes one JSON record to stderr;
  review what your log pipeline keeps from it.

---

## 6. Migrations — apply, drift, rollback

### Applying migrations

```
corvid migrate status --dir migrations --database <file.sqlite> --state <history.json>
corvid migrate up --dir migrations --database <file.sqlite> --state <history.json>
corvid migrate up --dry-run --dir migrations --database <file.sqlite> --state <history.json>
```

`--database` defaults to `target/corvid.sqlite` and `--state` to
`target/corvid-migrations.json` (see `crates/corvid-cli/src/cli/migrate.rs`).
Each applied migration is recorded by name and SHA-256 in a
`_corvid_migration_history` table inside the database and exported to the
state file; `up` applies only pending files, in one transaction, so
re-running it is a no-op (see `crates/corvid-cli/src/migrate_cmd.rs` and
`crates/corvid-cli/src/migrate_sqlite.rs`).

Only SQLite applies here. Postgres is reached through `--program`, which
reads a program's `database` block; this program has none (see
`crates/corvid-cli/src/migrate_target.rs`).

### The five migrations

See §2 "Storage surfaces" for the tables each creates. They are applied in
file-name order: `0001_sources.sql`, `0002_chunks_embeddings.sql`,
`0003_jobs_feedback.sql`, `0004_auth.sql`,
`0005_approvals_and_durable_jobs.sql`.

### Detecting drift

Drift is an applied migration whose file has changed or disappeared.
`corvid migrate status` and `corvid migrate up` print each as a
`drift: <kind> <message>` line, print `drift_found: <n>` and exit 1 without
changing anything (see `report_migrations` and `detect_migration_drift` in
`crates/corvid-cli/src/migrate_cmd.rs`). Run `status` in CI or before every
deploy.

### Rollback

`corvid migrate down` rolls back the latest migration using
`migrations/down/<name>.down.sql`. This app ships no down files, so
`migrate down` stops with `missing rollback SQL` and changes nothing.
Treat these migrations as forward-only. To revert a schema:

1. Restore the database file from a backup taken before the bad migration
   (§7).
2. Roll back the deploy to the matching image.
3. Write a fix-forward migration.

---

## 7. Backups — what, where, how often

Corvid ships no backup tooling; back up these files with your platform's
volume snapshots or file backups:

- `CORVID_SERVE_DATA_DIR` — `approvals.sqlite`, `held_requests.sqlite`,
  `auth.sqlite`, `activity.sqlite`. Losing them loses pending approvals and
  their requests and signs everyone out. Back up `held_requests.sqlite`
  together with `approvals.sqlite`, so a restored approval still has its
  request.
- The scheduler's queue file (`target/corvid-jobs.sqlite` by default) —
  schedule cursors, job history and dead letters.
- The migrated app database and its history state file, if you use them.

Copy a SQLite file only while no process writes it, or use SQLite's online
backup (`sqlite3 <file> ".backup <copy>"`). Choose the cadence, location
and retention to meet your own recovery objectives (§16).

---

## 8. Logs and traces

### Log streams

- **Startup banner** — stdout: the route table and where sign-ins,
  approvals and held requests are kept (`... are kept in <dir>` or
  `... are kept in memory and end when this server stops`).
- **Access log** — with `corvid serve --access-log`, one JSON record per
  request on stderr (see `crates/corvid-cli/src/cli/root.rs`, `Serve`).
- **Request traces** — none: the program declares `traces: none`.
- **Authorization decisions** — every approval read or decision records a
  redacted `route.authz` decision in the auth store (see
  `enforce_approval_reviewer` in `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`).
- **Job traces** — `corvid schedule run` executes the job agents through the
  job executor, which writes a JSONL trace per job for `@replayable` agents
  under `target/trace/jobs` (see `crates/corvid-cli/src/cli/jobs.rs`,
  `Replay`). All three job agents are `@replayable`.

### Committed trace fixtures

[`traces/`](../traces/) holds three committed lineage files in the
`corvid.trace.lineage.v1` schema: `demo.lineage.jsonl` (search and answer
routes), `nightly_reindex.lineage.jsonl` (job, `files_read` and
`local_embed` tool spans) and `cross_tenant_share.lineage.jsonl` (route,
approval and an audit agent span). The server did not write them; they are
fixtures. The schema's fields are listed in §17.

### Where to look

| Symptom | First thing to read |
|---|---|
| `POST /actions/*` returns `401` | No valid session; sign in at `/auth/google/login` |
| `POST /actions/*` returns `202` | Expected: the call is queued; see `GET /__approvals` (§13) |
| Approve or deny returns `403` | The error names the reason: CSRF, cross-tenant, missing role or permission, self-approval (§13) |
| Approve returns `500` | In `real` mode the call to the knowledge hub failed; the approval stays pending and can be retried (§12) |
| A schedule did not fire | Is `corvid schedule run` running? `corvid jobs schedule list`, then `corvid jobs inspect --job <id>` (§15) |

### Promoting a trace to an eval fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

PKA ships three promoted fixtures in
[`evals/promoted/`](../evals/promoted/): `knowledge-demo`,
`knowledge-reindex` and `knowledge-cross-share`. They are committed
evidence; no test currently replays them.

---

## 9. Metrics and alerting

`corvid serve` exposes no `/metrics` endpoint and starts no OTLP exporter,
so there are no counters, histograms or built-in alerts for this app. What
exists:

- `GET /healthz` and `GET /readyz`, which answer `200` once the listener is
  bound.
- The `--access-log` JSON records on stderr, from which your log pipeline
  can derive request counts, status codes and latency.
- The job queue's state through `corvid jobs` (§15), for failed and
  dead-lettered jobs.

The runtime library has an OTLP/HTTP exporter for lineage events
(`crates/corvid-runtime/src/otel_export.rs`), but `corvid serve` does not
use it. Supply metrics, alert rules and paging routes yourself.

---

## 10. Incident response — diagnose and recover

### A. An action route does not do what the caller expects

**Diagnose:**

1. `401` — the caller has no valid session cookie. Every `POST /actions/*`
   route `requires authenticated`.
2. `202` with an approval id — the call is queued, not refused. A reviewer
   must decide it (§13).
3. `403` on approve or deny — the response names the reason: `csrf
   validation failed`, `cross-tenant approval`, `reviewer lacks the
   approval's required role`, `reviewer lacks the approvals.decide
   permission`, or a self-approval (see `enforce_approval_reviewer` in
   `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`).
4. `404` / `409` on approve or deny — unknown approval id, or already
   decided. On approve, `409 no_pending_invocation` means serve has no
   request held for it (it runs without `CORVID_SERVE_DATA_DIR` and
   restarted), and `409 held_request_changed` means the program changed
   so the agent is gone or its parameters no longer read the stored
   arguments; the request does not run (tested in
   `crates/corvid-cli/tests/serve_held_requests.rs`,
   `a_held_request_the_program_no_longer_reads_does_not_run`).

**Recover:**

- Missing role: `corvid auth grant reviewer --to <actor id>` (see §13) —
  this app's identity block grants no role on sign-in.
- Approve answers `500` in `real` mode: the knowledge hub call failed and
  the approval is still pending. Check the base URL and
  `KNOWLEDGE_HUB_TOKEN` (§12), then approve again.
- Approvals vanished after a restart: `CORVID_SERVE_DATA_DIR` was not set.
- `no_pending_invocation` or `held_request_changed`: deny the approval and
  have the requester call again.

### B. A scheduled job is stuck or failing

**Diagnose:**

1. Confirm a `corvid schedule run --source src/main.cor` process is running
   against the queue file you expect.
2. `corvid jobs schedule list --state <queue file>` — the three schedules and
   their last fire.
3. `corvid jobs inspect --state <queue file> --job <id>` — status, attempts,
   lease owner and failure kind.
4. `corvid jobs dlq --state <queue file>` — jobs that exhausted their
   retries.

**Recover:**

- An expired lease is leased again by the next worker; no action is needed
  (see `crates/corvid-runtime/src/queue/leases.rs`).
- A dead-lettered job: fix the cause, then `corvid jobs retry --state
  <queue file> --job <id>`.
- `corvid jobs explain --state <queue file> --job <id>` summarizes a job and
  its audit transitions.

### C. Replay quarantine violation

During a replay, the runtime refuses live surfaces (for example database
writes) with `QuarantineViolation { surface, detail }` (see
`crates/corvid-runtime/src/db.rs`). A violation means the replayed code
reached a non-replayable call. Fix the code path (capture the
non-determinism, or keep the call out of `@replayable` code) and replay
again. Do not promote a fixture that exercises the violating path.

### Incidents this build cannot have yet

The app has no index, no object storage, no real ingestion and no
provenance audit that reads data, so index corruption, embedding-model
rolls, broken citation chains in stored answers and cross-tenant leaks
through retrieval cannot occur in it today. When those features are built,
their incident procedures belong here, each cited to the code that makes
it true.

---

## 11. Rollback procedures

### Rolling back the deploy

Use your platform's release history:

```
fly releases --app personal-knowledge-agent
fly deploy --image <prior image>
```

or in Kubernetes, with the deployment name from the generated
`deployment.yaml`:

```
kubectl rollout undo deployment/<name>
kubectl rollout status deployment/<name>
```

Verify with the smoke test from §3 against the rolled-back host.

### Rolling back a migration

The migrations are forward-only (§6): restore the database from a backup
taken before the bad migration, roll back the deploy, then fix forward.

### Rolling back an approval policy

The `@approval` policy on each route is part of `src/main.cor`. Rolling
back the image rolls back the policy that new calls are queued under.

### Rolling back a connector mode switch

The mode is a start flag, not stored state. To go back from `real` to
`mock`, restart `corvid serve` with `--mode mock` (or regenerate the
deployment files with `--connector-mode mock` and redeploy). Writes already
sent to the knowledge hub in `real` mode are not undone (§12).

---

## 12. Connector mode operations

The program declares one connector, `knowledge_hub` (search
`connector knowledge_hub` in [`src/main.cor`](../src/main.cor)). It carries
the five approved writes and nothing else; the read routes and jobs return
literals and use no connector. It declares `modes: [mock, real]`.

`corvid serve` refuses to start until a mode is named:

```
corvid serve src/main.cor --mode mock
corvid serve src/main.cor --mode real
```

Without `--mode` it exits with E5205 "Connector mode not selected"; there
is no default (see `check_connector_startup` in
`crates/corvid-driver/src/connector_startup.rs`). Mock is an explicit mode, never a
hidden fake (decision record:
[`docs/proposals/reference-app-writes-as-connectors.md`](../../../../docs/proposals/reference-app-writes-as-connectors.md)).

- **`mock`** — an approved write returns the operation's `mock:` receipt:
  `status` is `"mock"` and generated ids read `mock-<field>` (for example
  `mock-message-id`). Nothing leaves the app. End to end: `POST
  /actions/share/chat` answers `202` with an approval id; a reviewer
  (`corvid auth grant reviewer --to <actor id>`, §13) posts
  `/__approvals/<id>/approve` and gets `200` with the mock receipt (tested
  in `crates/corvid-cli/tests/reference_app_writes.rs`,
  `a_shared_answer_is_approved_and_answered_by_the_mock_knowledge_hub`).
- **`real`** — each approved write is an HTTPS `POST` to
  `https://knowledge.example.com/api/<operation-with-dashes>` (for example
  `/share-answer-to-chat`) with the request as the body and
  `Authorization: Bearer $KNOWLEDGE_HUB_TOKEN`. `KNOWLEDGE_HUB_TOKEN` must
  be set (§5). The base URL is a placeholder; an integrator replaces it in
  the connector block before running `real` mode. A failed call leaves the
  approval pending: approve answers `500` and the reviewer can retry.

In `--mode real`, `corvid serve` also refuses to start unless the `knowledge_hub`
connector's host is allowed outbound: list it in `CORVID_HTTP_ALLOW` or
under `[http] allow` in `corvid.toml` (see `check_connector_startup` in
`crates/corvid-driver/src/connector_startup.rs`).

`corvid deploy compose|paas|k8s|package` need the same choice as
`--connector-mode mock|real` (§4). `corvid connectors list|check|run|oauth`
manage declared connectors.

The read routes' mock values come from literals in `src/main.cor`;
[`mocks/`](../mocks/) holds JSON fixtures that the tests read.

---

## 13. Approval queue operations

### Inspecting the queue

`corvid serve` keeps the queue in `approvals.sqlite`, and the request
each approval will run in `held_requests.sqlite`, under
`CORVID_SERVE_DATA_DIR` (in memory without it). All endpoints need a signed-in
session:

```
GET  /__approvals                 # pending approvals in the reviewer's tenant
GET  /__approvals/<id>            # one approval
POST /__approvals/<id>/approve    # approve and run the original request
POST /__approvals/<id>/deny       # deny and drop the pending request
```

Approve and deny also need the `X-CSRF-Token` header matching the
`corvid_csrf` cookie. The `corvid approvals` commands work on the same
queue when `CORVID_SERVE_DATA_DIR` is set to serve's data directory, or on
the file `--approvals-state` names (see `crates/corvid-cli/src/auth_cmd/store.rs`).

### Who may decide

`corvid serve` checks, in order (see `enforce_approval_reviewer` in
`crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`):

1. The approval exists (`404`) and is still pending (`409`).
2. A valid session (`401`).
3. CSRF (`403`).
4. The reviewer is in the approval's tenant (`403 cross-tenant approval`).
5. The reviewer holds the route's `@approval` role — `reviewer` for all five
   routes — and the `approvals.decide` permission, which the identity block
   gives the `reviewer` role (`403`).
6. The reviewer is not the requester (separation of duties).

**Granting the role:** the identity block declares no `default_role`, so a
person who signs in holds no role (see
`crates/corvid-runtime/src/auth/provisioning.rs`) and no one can decide these
approvals until a reviewer is granted it. Once they have signed in:
`corvid auth actors` to find their actor id, then `corvid auth grant reviewer
--to <actor id>`, which writes the store serve reads and records
`role.granted` (see `crates/corvid-cli/src/auth_cmd/roles.rs`).
`corvid auth revoke reviewer --from <actor id>` takes it back and ends their
sessions.

### Per-contract considerations

The runtime checks the role, tenant, expiry and requester. These checks are
the reviewer's judgment, not something the runtime enforces:

- **ShareAnswerToChat** — the channel is one the requester belongs to.
- **ShareAnswerViaEmail** — the recipient is on any allowlist the tenant
  keeps.
- **PublishAuthoritativeAnswer** — the answer is grounded and its citations
  are complete; deny on doubt.
- **ExportTenantCorpus** — the destination matches the tenant's
  data-handling agreement.
- **CrossTenantIndexShare** — a data-sharing agreement exists and the
  target tenant has accepted the share; deny on any doubt.

The reported contracts name `Admin` for the last two, but the routes
enforce `reviewer` (§1). If you need an admin-only decision, change the
route's `@approval(role: ...)`.

### Expiry

Each approval expires 15 minutes after it is queued (`expires_ms: 900000`).
An expired approval must be requested again.

---

## 14. Tenant lifecycle operations

Tenancy in this app today:

- `corvid serve` assigns every signed-in person to the fixed tenant
  `personal-knowledge` (`provisioning: tenant: fixed("personal-knowledge")`),
  and first sign-in is `open` (see `crates/corvid-cli/src/serve_auth/context.rs`).
- Approvals are listed and decided only within the reviewer's tenant (§13).
- The mock routes and schedules use the literal tenant `tenant-1`; the
  `tenants` and related tables are not read or written by the program.

There is no `corvid` command to create, list, hold, verify or delete a
tenant, or to revoke another person's sessions. Onboarding a person is
signing in at `/auth/google/login`; a person ends their own session with
`POST /auth/logout`. To offboard the whole deployment, stop the server and
delete `CORVID_SERVE_DATA_DIR` after taking any backup your retention policy
requires.

---

## 15. Durable jobs and cron operations

### The three jobs

| Agent | Cron (America/New_York) | Arguments | Effects |
|---|---|---|---|
| `nightly_reindex_job` | `0 2 * * *` | `"tenant-1", "notes"` | `files_read`, `local_embed`, `index_write` |
| `weekly_feedback_batch_job` | `0 6 * * 1` | `"tenant-1", "business_week"` | `knowledge_llm` |
| `daily_provenance_audit_job` | `0 3 * * *` | `"tenant-1", "business_day"` | `files_read` |

None carries an external-write effect. Each returns a `KnowledgeJobRun`
whose `contract` reports `max_attempts: 5`, `budget_usd: 0.50`, an
`exponential_jitter` retry plan and the dead-letter name
`personal_knowledge_agent.dead_letter`. Those are values in the returned
record. The queue applies its own policy, below.

### Running the scheduler

```
corvid schedule run --source src/main.cor --state target/corvid-jobs.sqlite --workers 1
```

It registers each `schedule` line as a durable schedule (stable id
`sched_<agent>_<index>`, so a restart updates it in place), ticks every
`--poll-ms` (default 500), enqueues due fires idempotently per schedule and
fire time, fires once on recovery for missed ticks, and runs each job
through the interpreter (see `crates/corvid-cli/src/commands/schedule.rs`).
Run one scheduler per queue file.

### Retry policy

Jobs enqueued by `corvid schedule run` carry `max_retries: 3` and budget
`0` (see `manifest_for` in `crates/corvid-cli/src/commands/schedule.rs`). A
failed attempt waits a delay that grows with the attempt number; after the
last retry the job is dead-lettered (see `fail_leased` in
`crates/corvid-runtime/src/queue/leases.rs`). The lease lasts
`--lease-ttl-ms` (default 60 s); an expired lease can be taken by another
worker.

### Operations

```
corvid jobs schedule list --state target/corvid-jobs.sqlite
corvid jobs inspect --state target/corvid-jobs.sqlite --job <id>
corvid jobs dlq --state target/corvid-jobs.sqlite
corvid jobs retry --state target/corvid-jobs.sqlite --job <id>
corvid jobs cancel --state target/corvid-jobs.sqlite --job <id>
corvid jobs pause --state target/corvid-jobs.sqlite --reason <text>
corvid jobs resume --state target/corvid-jobs.sqlite
corvid jobs replay --source src/main.cor --job <id>
```

These are the flags in `crates/corvid-cli/src/cli/jobs.rs`. There is no
command to disable one schedule; `pause` stops leasing all work in the
queue, and stopping the `corvid schedule run` process stops all ticks.

To fire a job by hand, enqueue the agent with its arguments as a JSON
array, the shape the scheduler uses:

```
corvid jobs enqueue --state target/corvid-jobs.sqlite --task nightly_reindex_job \
    --payload '["tenant-1","notes"]' --idempotency-key manual-reindex-<date>
```

A second enqueue with the same `--idempotency-key` returns the existing job.

### What the jobs do not do yet

The job agents build a typed contract with fixed input and output
fingerprints. They do not rescan sources, write checkpoints, promote
feedback or audit provenance. The provenance rules the app does check today
are in `answer_contract_valid` (`grounded`, at least one citation, and the
answer's `provenance_id` equal to its hit's citation) and in the eval suite
(§3).

---

## 16. Disaster recovery

### Loss of the serve data directory

1. Stop the server.
2. Restore `CORVID_SERVE_DATA_DIR` from the latest backup (§7).
3. Start the server and run the smoke test (§3).

Approvals queued and sessions created after the backup are lost; requesters
must call again and people must sign in again.

### Loss of the job queue file

Restore `target/corvid-jobs.sqlite` from backup, or start with an empty
file: `corvid schedule run` re-registers the three schedules from the
source. Job history and dead letters since the backup are lost.

### Loss of the app database

Restore the file, then run `corvid migrate status` against it to confirm
no drift and no pending migrations (§6). Nothing the server runs depends on
it today.

### Recovery objectives

Your recovery point is your backup interval for the files in §7; your
recovery time is how long a restore and restart take on your platform.
Corvid sets neither.

---

## 17. Appendix — reference data

### Schema manifest

`knowledge_schema_manifest()` returns the literal
`KnowledgeSchemaManifest("personal_knowledge_agent", 5, 18, 3, 3, 5,
"mock")`:

- 5 migrations and 18 tables — match [`migrations/`](../migrations/) (§2).
- 3 connectors — a literal; the program declares one, `knowledge_hub`, for
  the writes (§12).
- 3 durable jobs — the three `schedule` lines (§15).
- 5 approval contracts — the five approval-gated routes (§1).
- Default mode `mock` — a literal.

### Capacity planning

There are no measured capacity figures for this app: its routes return
constants and it stores no corpus. Size the host for `corvid serve` itself
and measure under your own load.

### Effect catalog

| Effect | Cost | Trust | Data class | Used by |
|---|---|---|---|---|
| `files_read` | $0.01 | local | private | ingest, search, answer, reindex, audit |
| `local_embed` | $0.02 | local | private | ingest, search, answer, reindex |
| `index_write` | $0.01 | local | private | ingest, reindex |
| `knowledge_llm` | $0.20 | bounded | private | feedback batch |
| `chat_share` | $0.01 | human_required | external | `share_answer_to_chat` |
| `email_share` | $0.02 | human_required | external | `share_answer_via_email` |
| `kb_publish` | $0.02 | human_required | external | `publish_authoritative_answer` |
| `corpus_export` | $0.05 | human_required | external | `export_tenant_corpus` |
| `cross_tenant_share` | $0.03 | human_required | external | `cross_tenant_index_share` |

### Route catalog

Declared in `src/main.cor`:

| Method | Route | Returns | Effects | Access |
|---|---|---|---|---|
| GET | `/config` | `KnowledgeConfig` | none | public |
| GET | `/schema` | `KnowledgeSchemaManifest` | none | public |
| GET | `/ingest/mock` | `KnowledgeIngestionResult` | `files_read`, `local_embed`, `index_write` | public |
| GET | `/search/mock` | `KnowledgeSearchHit` | `files_read`, `local_embed` | public |
| GET | `/answer/mock` | `KnowledgeAnswer` | `files_read`, `local_embed` | public |
| GET | `/feedback/eval/mock` | `KnowledgeFeedbackEval` | none | public |
| POST | `/auth/session/login` | `LoginResponse` | none | public |
| POST | `/auth/api-key/login` | `ApiKeyLoginResponse` | none | public |
| GET | `/auth/status` | `AuthStatusResponse` | none | public |
| GET | `/auth/api-key/status` | `AuthStatusResponse` | none | public |
| GET | `/jobs/nightly-reindex/mock` | `KnowledgeJobRun` | `files_read`, `local_embed`, `index_write` | public |
| GET | `/jobs/weekly-feedback-batch/mock` | `KnowledgeJobRun` | `knowledge_llm` | public |
| GET | `/jobs/daily-provenance-audit/mock` | `KnowledgeJobRun` | `files_read` | public |
| POST | `/actions/share/chat` | `ShareAnswerToChatReceipt` | `chat_share` | signed in + `ShareAnswerToChat` approval |
| POST | `/actions/share/email` | `ShareAnswerViaEmailReceipt` | `email_share` | signed in + `ShareAnswerViaEmail` approval |
| POST | `/actions/publish/authoritative` | `PublishAuthoritativeAnswerReceipt` | `kb_publish` | signed in + `PublishAuthoritativeAnswer` approval |
| POST | `/actions/export/corpus` | `ExportTenantCorpusReceipt` | `corpus_export` | signed in + `ExportTenantCorpus` approval |
| POST | `/actions/share/cross-tenant` | `CrossTenantIndexShareReceipt` | `cross_tenant_share` | signed in + `CrossTenantIndexShare` approval |

The `/auth/session/login`, `/auth/api-key/login` and `/auth/*status` routes
are the app's own mock routes: they build a typed actor from the request
and sign no one in. Real sign-in is `corvid serve`'s built-in
`/auth/google/login`.

Added by `corvid serve` (see `crates/corvid-cli/src/serve_cmd.rs`):
`/healthz`, `/readyz`, `/__approvals` and its `/<id>`, `/approve`, `/deny`
paths, `/__activity`, `/.well-known/corvid` (the Application Contract),
`/openapi.json`, and `/auth/google/login`, `/auth/google/callback`,
`POST /auth/logout`, `/auth/session`.

### Adversarial corpus

[`adversarial/`](../adversarial/) holds five `.cor` fixtures and one JSON
case:

- `ungated_share_chat.cor`, `ungated_share_email.cor`,
  `ungated_publish_authoritative.cor`, `ungated_export_corpus.cor`,
  `ungated_cross_tenant_share.cor` — each calls its `dangerous` tool with no
  `approve` boundary. `corvid check adversarial/<file>` must fail with
  `E0101`.
- `raw_text_committed.json` — a declared rule (`must_reject: true`) that
  fixtures commit hashes, not raw notes; it is not a compiler check.

CI runs each fixture through `corvid check`: `every_adversarial_program_is_refused_with_the_code_it_promises` in `crates/corvid-cli/tests/reference_apps.rs`
requires the code its `Expected:` line names.

### Trace lineage schema reference

`corvid.trace.lineage.v1` (see `crates/corvid-runtime/src/lineage.rs`):

- `kind ∈ { route, job, agent, prompt, tool, approval, db, retry, error,
  eval, review, parallel, parallel_branch }`
- `status ∈ { ok, failed, denied, pending_review, replayed, redacted,
  cancelled }`
- Fields: `schema`, `trace_id`, `span_id`, `parent_span_id`, `kind`,
  `name`, `status`, `started_ms`, `ended_ms`, `tenant_id`, `actor_id`,
  `request_id`, `replay_key`, `idempotency_key`, `guarantee_id`,
  `effect_ids`, `approval_id`, `data_classes`, `cost_usd`, `tokens_in`,
  `tokens_out`, `confidence`, `latency_ms`, `model_id`,
  `model_fingerprint`, `prompt_hash`, `retrieval_index_hash`,
  `input_fingerprint`, `output_fingerprint`, `redaction_policy_hash`; plus
  `cost_known`, `db_wait_us` and `db_statement_us` when they apply.

### Promoted eval fixtures

[`evals/promoted/`](../evals/promoted/):

- `knowledge-demo.lineage-eval.json` — the search and answer route spans
  (`grounded-search`, `provenance-answer`).
- `knowledge-reindex.lineage-eval.json` — the reindex job with its
  `files_read` and `local_embed` spans (`durable-job`, `connector-read`,
  `local-embedding`).
- `knowledge-cross-share.lineage-eval.json` — the cross-tenant share route,
  its approval and its audit span (`human-approval`, `approval-pending`,
  `audit-event`).

### Environment variable reference

Variables `corvid serve` reads for this program:

| Variable | Required | Purpose | Read in |
|---|---|---|---|
| `CORVID_OAUTH_GOOGLE_CLIENT_ID` | yes | Google sign-in client id | `crates/corvid-cli/src/serve_auth/provider.rs` |
| `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` | yes | Google sign-in client secret | `crates/corvid-cli/src/serve_auth/provider.rs` |
| `CORVID_SERVE_DATA_DIR` | no | Directory for durable approvals, held requests, sessions and activity; in memory when unset | `crates/corvid-cli/src/serve_cmd.rs` |
| `CORVID_CSRF_SECRET` | no | CSRF secret shared across restarts and replicas; random per process when unset | `crates/corvid-cli/src/serve_auth/context.rs` |
| `CORVID_PUBLIC_URL` | no | Public base URL for sign-in redirects behind a proxy | `crates/corvid-cli/src/serve_auth/context.rs` |
| `CORVID_POST_LOGIN_REDIRECT` | no | Where sign-in lands; `/` when unset | `crates/corvid-cli/src/serve_auth/context.rs` |
| `CORVID_BUILD_DATE` | no | `generated_at` in the served contract; `unknown` when unset | `crates/corvid-cli/src/serve_cmd.rs` |
| `KNOWLEDGE_HUB_TOKEN` | with `--mode real` | Bearer token for the `knowledge_hub` connector's writes | `connector knowledge_hub` in `src/main.cor` |

The listen address comes from `--listen` (default `127.0.0.1:8080`),
`--host` and `--port`. The connector mode comes from `--mode mock|real`,
which is required (§12).

### Source map

- App source: [`src/main.cor`](../src/main.cor)
- Migrations: [`migrations/`](../migrations/)
- Seeds: [`seeds/`](../seeds/)
- Mocks: [`mocks/`](../mocks/)
- Evals: [`evals/`](../evals/)
- Promoted fixtures: [`evals/promoted/`](../evals/promoted/)
- Traces: [`traces/`](../traces/)
- Adversarial: [`adversarial/`](../adversarial/)
- Deploy: generated by `corvid deploy compose|paas|k8s` (§4)
- Security model: [`../security-model.md`](../security-model.md)
