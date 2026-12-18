# Personal Executive Agent — Operator Runbook

This runbook covers running the Personal Executive Agent backend in
development, staging, and production. The PEA is a reference Corvid
application: it models inbox triage, reply drafts, meeting preparation,
daily briefs, task extraction and follow-ups, and puts every external write
behind an approval.

Every procedure below names only commands, files and behavior that exist
today, with a pointer to the code or test that makes it true. Where Corvid
ships nothing for a need (metrics, alert routing, a Postgres backend for this
app), the section says so and the operator supplies it.

**What the app is today.** The routes return fixed demo values built in
[`src/main.cor`](../src/main.cor); the program declares no `database` block,
so the served program does not read or write the tables the migrations
create. It declares one connector, `workspace`, whose five `dangerous`
operations are the app's external writes; they run only after an approval,
in the connector mode the operator names when starting `corvid serve` (§12).
The migrations, seeds, mock fixtures and connector manifest are the app's
data model and fixtures, held true by
`crates/corvid-cli/tests/reference_apps.rs`.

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
14. [Durable jobs and cron operations](#14-durable-jobs-and-cron-operations)
15. [Disaster recovery](#15-disaster-recovery)
16. [Appendix — reference data](#16-appendix--reference-data)

---

## 1. Service overview

### What the Personal Executive Agent does

The source declares four scheduled jobs (`schedule` declarations at the end
of [`src/main.cor`](../src/main.cor)) and a typed HTTP surface:

- `daily_brief_job` (cron `0 7 * * 1-5`, zone `America/New_York`) — the
  morning brief job.
- `meeting_prep_job` (cron `0 6 * * 1-5`, zone `America/New_York`) — the
  meeting preparation job.
- `email_triage_job` (cron `*/10 8-18 * * 1-5`, zone `America/New_York`) —
  the inbox triage job. The triage contract check
  (`inbox_triage_contract_valid`) requires a confidence of at least 0.8.
- `follow_up_job` (cron `*/15 8-18 * * 1-5`, zone `America/New_York`) — the
  follow-up job; its contract carries the approval label
  `SendExecutiveFollowUp`.

Each job builds and returns a typed `ExecutiveJobRun` record; none of them
calls a model or a provider yet.

Five dangerous writes are declared, as `dangerous` operations of the
`connector workspace` block in [`src/main.cor`](../src/main.cor). Each is
reached only through an agent whose body starts with an `approve` statement,
served by an approval-gated `POST` route:

| Approve label | Operation | Effect | Route |
|---|---|---|---|
| `SendFollowUpEmail` | `send_follow_up_email` | `send_email` | `POST /actions/follow-up/send` |
| `EditCalendarEvent` | `edit_calendar_event` | `calendar_write` | `POST /actions/calendar/edit` |
| `EditTaskItem` | `edit_task_item` | `task_write` | `POST /actions/task/edit` |
| `SendChatMessage` | `send_chat_message` | `chat_write` | `POST /actions/chat/send` |
| `ExternalCalendarShare` | `external_calendar_share` | `calendar_share` | `POST /actions/calendar/share` |

The policy `corvid serve` enforces for each of these routes is the route's
`@approval(...)` line: role `reviewer`, a 15-minute expiry
(`expires_ms: 900000`), a `$5.00` cost ceiling, irreversible (see
`crates/corvid-cli/src/serve_approval.rs`). Section 16 lists the separate
contract values the program returns as data.

### What the Personal Executive Agent does not do

- Run a dangerous write without an approval: calling one without a preceding
  `approve` is compile error `E0101`
  (see `crates/corvid-types/src/errors/error_kind.rs`).
- Talk to a mail, calendar, task or chat provider directly. The five writes
  go to one HTTP endpoint, the `workspace` connector's base URL
  (`https://workspace.example.com/api`, a placeholder an integrator
  replaces), and only in `--mode real`. In `--mode mock` an approved write
  returns the operation's `mock:` receipt (status `"mock"`) and sends
  nothing. The five connector bindings (`email`, `calendar`, `tasks`,
  `chat`, `files`) are fixed demo records, not declared connectors.
- Make autonomous decisions in finance, legal, or regulated domains. Those
  are explicit non-goals; the security model
  [`security-model.md`](../security-model.md) names them.

---

## 2. Architecture map

### Process layout

Two kinds of process, each a `corvid` command:

```
+------------------------------+      +--------------------------------+
|  corvid serve src/main.cor   |      |  corvid schedule run           |
|  HTTP routes from main.cor,  |      |    --source src/main.cor       |
|  /healthz, /readyz,          |      |  registers the 4 schedules,    |
|  /openapi.json,              |      |  fires them into the durable   |
|  /.well-known/corvid,        |      |  job queue and runs them with  |
|  /__approvals, /__activity   |      |  its worker pool               |
+--------------+---------------+      +---------------+----------------+
               |                                      |
               v                                      v
  CORVID_SERVE_DATA_DIR (optional):       queue state (SQLite file,
  approvals.sqlite, activity.sqlite,      default target/corvid-jobs.sqlite)
  held_requests.sqlite, auth.sqlite;      + per-job traces in
  in memory when unset
                                          target/trace/jobs/<job-id>.jsonl
```

- `corvid serve` serves the routes, the health routes and the built-in
  endpoints (see `crates/corvid-cli/src/serve_cmd.rs`).
- `corvid schedule run` turns each `schedule` declaration into a durable
  cron schedule and runs the fired jobs (see
  `crates/corvid-cli/src/commands/schedule.rs`). `corvid jobs run --source
  src/main.cor` runs a worker pool over the same queue without the
  scheduler (see `crates/corvid-cli/src/commands/jobs.rs`).
- The app's own SQLite database (`data/pea.sqlite` below) is created by
  `corvid migrate` and loaded from `seeds/`; no process reads it yet.

Corvid ships no metrics endpoint and no OTLP exporter process; see §9.

### Routes

The `server personal_executive_agent_api` block declares 28 routes. The
operational subset:

- `GET /schema` — the manifest returned by `executive_schema_manifest()`.
  First check after deployment (tested in
  `crates/corvid-cli/tests/serve_smoke.rs`).
- `GET /schema/tenant`, `GET /schema/user`, `GET /schema/inbox-thread`,
  `GET /schema/draft-reply`, `GET /schema/calendar-event`,
  `GET /schema/meeting-prep`, `GET /schema/daily-brief`,
  `GET /schema/task`, `GET /schema/follow-up` — typed schema probes.
- `GET /inbox/triage/mock`, `GET /drafts/reply/mock`,
  `GET /calendar/schedule/mock`, `GET /jobs/durable/mock`,
  `GET /brief/daily/mock`, `GET /meeting-prep/mock`, `GET /follow-ups/mock`
  — deterministic demo flows.
- `POST /auth/session/login`, `POST /auth/api-key/login`,
  `GET /auth/status`, `GET /auth/api-key/status` — demo auth records (they
  return fixed values; real sign-in is the `identity` block's
  `/auth/google/login` route, see `crates/corvid-cli/src/serve_auth/routes.rs`).
- `GET /approvals/follow-up`, `GET /approvals/surface` — the approval
  records the program models.
- `POST /actions/follow-up/send`, `POST /actions/calendar/edit`,
  `POST /actions/task/edit`, `POST /actions/chat/send`,
  `POST /actions/calendar/share` — the five approval-gated execute actions.
  Each `requires authenticated` and carries an `@approval` policy.

Built-in routes every `corvid serve` adds (see
`crates/corvid-cli/src/serve_cmd.rs`): `GET /healthz` and `GET /readyz`
(both answer `200` once the server is up), `GET /openapi.json`,
`GET /.well-known/corvid` (the Application Contract), `GET /__approvals`,
`GET /__approvals/:id`, `POST /__approvals/:id/approve`,
`POST /__approvals/:id/deny`, and `GET /__activity`.

### Durable jobs

The four job agents are `@replayable` and each returns an
`ExecutiveJobRun` holding an `ExecutiveJobContract`:

| Job | Cron | Effects | Contract approval label |
|---|---|---|---|
| `daily_brief_job` | `0 7 * * 1-5` | `inbox_read`, `calendar_read`, `executive_llm` | none |
| `meeting_prep_job` | `0 6 * * 1-5` | `inbox_read`, `calendar_read`, `executive_llm` | none |
| `email_triage_job` | `*/10 8-18 * * 1-5` | `inbox_read`, `executive_llm`, `task_write` | none |
| `follow_up_job` | `*/15 8-18 * * 1-5` | `inbox_read`, `executive_llm`, `send_email`, `task_write` | `SendExecutiveFollowUp` |

The contract records 5 attempts, a `$0.75` budget and an
`exponential_jitter` retry plan (1 s to 600 s) as data. The queue does not
read those values. What the queue applies to a scheduled job is what
`corvid schedule run` registers: at most 3 retries, no budget, missed-fire
policy `fire_once_on_recovery`, schedule id `sched_<agent>_<index>` (see
`crates/corvid-cli/src/commands/schedule.rs`). A failed attempt waits
1 s × the attempt number before the next one, and a job past its retries
moves to `dead_lettered` (see `crates/corvid-runtime/src/queue/leases.rs`).

Replaying a recorded job quarantines its side effects: a write during replay
fails with `QuarantineViolation` instead of reaching the outside world (see
`crates/corvid-runtime/src/db.rs` and
[`docs/phases/phase-38-replay-quarantine.md`](../../../../docs/phases/phase-38-replay-quarantine.md)).

### Connectors

One connector is declared: `connector workspace` in
[`src/main.cor`](../src/main.cor), with `base_url
"https://workspace.example.com/api"`, `auth: bearer(secret("WORKSPACE_TOKEN"))`
and `modes: [mock, real]`. Its five `dangerous` operations
(`send_follow_up_email`, `edit_calendar_event`, `edit_task_item`,
`send_chat_message`, `external_calendar_share`) are each a `POST` of the
request to the base URL plus the operation's name with dashes (for example
`/send-follow-up-email`), with a `mock:` receipt whose `status` is `"mock"`.
Which of the two runs is the mode named at startup (§12).

Five connector bindings are also modeled (`email`, `calendar`, `tasks`,
`chat`, `files`): as demo records in `src/main.cor`, as seed rows in
`executive_connector_accounts`, and in
[`connectors/mock_manifest.json`](../connectors/mock_manifest.json), where
each has `approval_required: true` and `replay_policy: quarantine_writes`
(tested in `crates/corvid-cli/tests/reference_apps.rs`). These are data, not
`connector` declarations: binding a separate mail, calendar, task or chat
provider per tenant is not built for this app.

### Tables (12)

The five migrations under [`migrations/`](../migrations/) create 12 tables
(tested in `crates/corvid-cli/tests/reference_apps.rs`):

- `0001_identity.sql` — `executive_tenants`, `executive_users`
- `0002_connector_accounts.sql` — `executive_connector_accounts`
- `0003_work_items.sql` — `executive_inbox_threads`,
  `executive_draft_replies`, `executive_tasks`, `executive_follow_ups`
- `0004_calendar_and_briefs.sql` — `executive_calendar_events`,
  `executive_meeting_prep_packets`, `executive_daily_briefs`
- `0005_approvals_jobs_traces.sql` — `executive_job_runs`,
  `executive_approval_audits`

The durable queue, approval queue and sign-in stores are separate SQLite
files the runtime creates itself (see §7).

---

## 3. Setup — local development

### Prerequisites

- A Rust toolchain at the workspace's `rust-version` (1.98, in the root
  `Cargo.toml`), to build the `corvid` CLI from this repo:
  ```bash
  cargo install --path crates/corvid-cli
  ```
  Or run via `cargo run -q -p corvid-cli --`.
- The `sqlite3` shell, only to load the seed file and inspect databases. The
  runtime bundles its own SQLite.

No provider credentials are needed in `--mode mock`. `corvid serve` does
need the two sign-in variables the `identity` block reads (any values work
locally; real Google sign-in needs real ones), and a connector mode named on
the command line (§12).

### Boot from a fresh clone

```bash
# From the repository root: generate the deployment files. The generated
# .env.example names each variable the program reads.
corvid deploy compose examples/backend/personal_executive_agent \
  --connector-mode mock \
  --out examples/backend/personal_executive_agent/deploy/compose
cd examples/backend/personal_executive_agent
cp deploy/compose/.env.example .env.local     # fill in the values
export $(grep -v '^#' .env.local | xargs)

# 1. Type-check the source.
corvid check src/main.cor

# 2. Apply the migrations to a fresh SQLite database.
mkdir -p data
corvid migrate up --dir migrations --database data/pea.sqlite \
  --state data/pea-migrations.json

# 3. Load the seed fixtures.
sqlite3 data/pea.sqlite < seeds/demo.sql

# 4. Run the typed evals.
corvid eval evals/hardening_eval.cor

# 5. Boot the server (default address 127.0.0.1:8080). The mode is
#    required: approved writes return mock receipts and send nothing.
corvid serve src/main.cor --mode mock

# 6. Smoke check in another shell.
curl -i http://127.0.0.1:8080/healthz
curl http://127.0.0.1:8080/schema
curl http://127.0.0.1:8080/jobs/durable/mock
```

`corvid deploy compose` needs the app's folder path, not `.`: it names the
generated files after the folder (see
`crates/corvid-cli/src/deploy_cmd/compose.rs`). `corvid serve` refuses to
start, naming the variable, when `CORVID_OAUTH_GOOGLE_CLIENT_ID` or
`CORVID_OAUTH_GOOGLE_CLIENT_SECRET` is unset (see
`crates/corvid-cli/src/serve_auth/context.rs`), and refuses with `E5205
Connector mode not selected` when `--mode` is missing (see
`check_connector_startup` in `crates/corvid-driver/src/connector_startup.rs`). The eval prints
`1 passed, 0 failed` (tested in `crates/corvid-cli/tests/reference_apps.rs`).

Expected: `GET /schema` returns
`{"service":"personal_executive_agent","migration_count":5,"table_count":12,"connector_count":5,"job_count":4,"approval_count":5,"default_mode":"mock"}`.
These numbers are constants in `executive_schema_manifest()`, not readings
of the database: the response proves the right program is being served, not
that migrations ran. Check migrations with `corvid migrate status` (§6).
`connector_count` counts the five modeled bindings (§2), not `connector`
declarations (there is one, `workspace`), and `default_mode` is fixed data,
not the mode `corvid serve` was started with.

To see an approved write run end to end in mock mode, follow the test
`a_follow_up_email_is_approved_and_answered_by_the_mock_workspace` in
`crates/corvid-cli/tests/reference_app_writes.rs`: a signed-in user's
`POST /actions/follow-up/send` answers `202` with an approval id; a reviewer
(granted with `corvid auth grant reviewer --to <actor id>`, §13) sends
`POST /__approvals/<id>/approve` and gets `200` with the mock receipt
(`"status":"mock"`, `"message_id":"mock-message-id"`). No email is sent.

### Workday simulation

To run the jobs without waiting for cron, enqueue them by agent name (the
queue's task is the agent's name; a task naming no agent is skipped, see
`crates/corvid-vm/src/jobs.rs`). The payload is the agent's arguments as a
JSON array:

```bash
corvid jobs enqueue --state data/pea-jobs.sqlite --task daily_brief_job \
  --payload '["active_users", "business_day"]' --max-retries 5 \
  --budget-usd 0.75 --effect-summary "executive.daily_brief" \
  --replay-key "executive:daily_brief:active_users:business_day"

corvid jobs enqueue --state data/pea-jobs.sqlite --task email_triage_job \
  --payload '["active_users", "workday_window"]' --max-retries 5 \
  --budget-usd 0.75 --effect-summary "executive.email_triage" \
  --replay-key "executive:email_triage:active_users:workday_window"

corvid jobs run --source src/main.cor --state data/pea-jobs.sqlite \
  --workers 2 --lease-ttl-ms 60000 --max-runtime-ms 30000
```

Inspect outcomes:

```bash
corvid jobs inspect --state data/pea-jobs.sqlite --job <job-id>
corvid jobs explain --state data/pea-jobs.sqlite --job <job-id>
```

### Connector manifest drift check

```bash
corvid connectors check \
  --baseline connectors/mock_manifest.json \
  --observed connectors/mock_manifest.json --narrate
```

`--baseline` with `--observed` runs the structural drift detector over two
JSON files and exits non-zero on any drift (see
`crates/corvid-cli/src/cli/connectors.rs`). Comparing the manifest with
itself reports no drift; compare it with a recorded provider response to
check a real shape.

### Adversarial corpus

Six cases live under [`adversarial/`](../adversarial/):

- `ungated_send.cor` and `ungated_share.cor` — a dangerous tool called
  without an `approve`. `corvid check` refuses each with `E0101`:
  ```bash
  corvid check adversarial/ungated_send.cor
  # expects: error E0101 — dangerous tool called without a prior approve
  ```
  CI checks both (`every_adversarial_program_is_refused_with_the_code_it_promises` in `crates/corvid-cli/tests/reference_apps.rs`).
- `missing_replay_key.json`, `provider_secret_in_source.json`,
  `real_connector_default.json`, `unredacted_trace.json` — case records
  (`case`, `must_reject`, `reason`). No command runs them. The one checked
  mechanically: the raw body marker in `unredacted_trace.json` must not
  appear in `traces/demo.lineage.jsonl`, and that trace must carry the
  redaction hash (tested in `crates/corvid-cli/tests/reference_apps.rs`).

---

## 4. Setup — staging and production deployment

### Deployment files

The deployment files come from the program, so they always match what it
reads. Generate them from the repository root:

```
corvid deploy compose examples/backend/personal_executive_agent --connector-mode real --out deploy/compose   # Dockerfile, docker-compose.yml, .env.example
corvid deploy paas examples/backend/personal_executive_agent --connector-mode real --out deploy/paas         # Dockerfile, fly.toml, render.yaml, secrets.example
corvid deploy k8s examples/backend/personal_executive_agent --connector-mode real --out deploy/k8s           # deployment.yaml (Deployment + Service)
```

The program declares a connector, so `corvid deploy compose`, `paas`, `k8s`
and `package` refuse to run without `--connector-mode mock` or
`--connector-mode real`; there is no default. Use `mock` for a staging
deploy that must send nothing, `real` for production.

Each names every variable the program reads, and nothing else (see
`crates/corvid-cli/src/deploy_cmd/needs.rs`; tested in
`crates/corvid-cli/tests/deploy_manifests.rs`). For this program that is
`CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`,
plus `WORKSPACE_TOKEN` with `--connector-mode real` only. Set them in the
platform's secret store before the first deploy.

What the generated files run (see `crates/corvid-cli/src/deploy_cmd/`):

- The container command is `corvid serve /app/src/main.cor --listen
  0.0.0.0:8000 --mode <mode>`, with the mode given to `--connector-mode`.
- Kubernetes probes `GET /readyz` (readiness) and `GET /healthz`
  (liveness) on port 8000; the Dockerfile and Compose healthchecks run
  `corvid check /app/src/main.cor`.
- Only `corvid serve` is deployed. The scheduler (`corvid schedule run`) is
  not in any generated file; run it as your own second process (§14).
- `CORVID_SERVE_DATA_DIR` is not set, so pending approvals, the requests
  they hold, sessions and the activity log live in memory and are lost on
  restart. Set `CORVID_SERVE_DATA_DIR=/data` (Compose mounts a volume
  there) to keep them; an approval decided after a restart then still runs
  the request it held (see `crates/corvid-cli/src/serve_cmd.rs` and
  `crates/corvid-cli/src/serve_cmd/held_requests.rs`; tested in
  `crates/corvid-cli/tests/serve_held_requests.rs`,
  `an_approval_decided_after_a_restart_runs_the_request_it_held`).

Then:

- Fly.io: `fly deploy --config deploy/paas/fly.toml`, or `corvid ship --to fly`
  to build and deploy in one step (`corvid ship --plan` prints the plan and
  deploys nothing).
- Kubernetes: `kubectl apply -f deploy/k8s/deployment.yaml`. The generated
  object names are the folder name written as a DNS label,
  `personal-executive-agent` (see `dns_label` in
  `crates/corvid-cli/src/deploy_cmd/mod.rs`). Point `image:` at your built
  image before applying.
- Docker Compose: `docker compose -f deploy/compose/docker-compose.yml up -d`.

### Container build

```bash
cd examples/backend/personal_executive_agent
docker build -t pea:$(git rev-parse --short HEAD) -f deploy/compose/Dockerfile .
```

The build context is the app folder. The Dockerfile downloads a released
`corvid` build, and the final stage (`gcr.io/distroless/python3-debian12`)
holds the `corvid` binary, the standard library, the Python runtime support,
and the app's `src/`, plus whichever of `corvid.toml`, `tools.py`,
`migrations/`, `evals/` and `traces/` the app folder has (see
`crates/corvid-cli/src/deploy_cmd/package.rs`). This app has no
`corvid.toml`, so none is copied.

### First production boot — sequence of operations

1. Apply migrations to the database file on the volume. `corvid serve` does
   not migrate and does not check the schema at startup; migrations are an
   operator step.
   ```bash
   corvid migrate up --dir migrations --database /data/pea.sqlite \
     --state /data/pea-migrations.json
   corvid migrate status --dir migrations --database /data/pea.sqlite \
     --state /data/pea-migrations.json
   ```
2. Load the seed data only for a fresh demo database. Otherwise skip.
   ```bash
   sqlite3 /data/pea.sqlite < seeds/demo.sql
   ```
3. Start `corvid serve` with `--mode real` (or `--mode mock`),
   `CORVID_SERVE_DATA_DIR` and `CORVID_PUBLIC_URL` set, the two sign-in
   variables present and, for `--mode real`, `WORKSPACE_TOKEN` set.
   `corvid serve` opens the approval queue and activity store, then checks
   the connector mode, and refuses with `E5205` before it binds the
   listener if none is named (see `check_connector_startup` in
   `crates/corvid-driver/src/connector_startup.rs`). It then opens the held-request
   store; with a data directory it refuses to start if an approval-gated
   route or action has a parameter that cannot be stored faithfully (a
   `Secret` or an upload), naming it. This app has none (see
   `unholdable_entry_points` in
   `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
4. Start the scheduler with `--source` pointing at the deployed source.
   `corvid schedule run` requires `--source`, and refuses a source with no
   `schedule` declarations (see `crates/corvid-cli/src/commands/schedule.rs`).
   ```bash
   corvid schedule run --source src/main.cor --state /data/pea-jobs.sqlite
   ```
5. Check `GET /readyz` and `GET /schema`.
6. Run the eval suite from a checkout of the deployed commit:
   ```bash
   corvid eval evals/hardening_eval.cor
   ```

Postgres: this program declares no `database` block, so `corvid migrate
--program` has nothing to target and the migrations run against a SQLite
file (see `crates/corvid-cli/src/migrate_target.rs`). The job queue and the
approval store are SQLite files too.

---

## 5. Secrets management

### Inventory of secrets

| Secret | Read by | What happens when it is missing |
|---|---|---|
| `CORVID_OAUTH_GOOGLE_CLIENT_ID`, `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` | `corvid serve`, for the `identity` block's `google` provider | Refuses to start, naming the variable (see `crates/corvid-cli/src/serve_auth/context.rs`) |
| `WORKSPACE_TOKEN` | `corvid serve --mode real`, sent as `Authorization: Bearer` on each write to the `workspace` connector (`auth: bearer(secret("WORKSPACE_TOKEN"))` in [`src/main.cor`](../src/main.cor)) | Must be set for `--mode real`; the deploy files list it only for `--connector-mode real` |
| `CORVID_CSRF_SECRET` (optional) | `corvid serve`, for the sign-in CSRF tokens | A random secret is made per process, so tokens do not survive a restart or match across replicas (see `crates/corvid-cli/src/serve_auth/context.rs`) |
| Release signing key | `corvid build --target=cdylib --sign <key>`, or `CORVID_SIGNING_KEY` when `--sign` is not given, at release time | No signature is added; keep it in a hardware token or HSM, never in the running process |
| `CORVID_DEPLOY_SIGNING_KEY` | `corvid deploy package` and `corvid ship --image-only`, to sign the build attestation | The command fails before writing any file (see `crates/corvid-cli/src/deploy_cmd/package.rs`) |

The one provider token is `WORKSPACE_TOKEN`, declared as a secret in the
`workspace` connector; it lives in the environment or secret store, never in
source.

### Secret storage in development

The generated `.env.example` names each environment variable the program
reads, with what reads it, and nothing else. Copy it to `.env.local` and
fill it in. The repository `.gitignore` excludes `.env.*` except
`.env.example`.

```dotenv
# deploy/compose/.env.example, as generated for this program with
# --connector-mode mock
# sign-in provider `google` client id
CORVID_OAUTH_GOOGLE_CLIENT_ID=
# sign-in provider `google` client secret
CORVID_OAUTH_GOOGLE_CLIENT_SECRET=
```

Generated with `--connector-mode real`, it also lists `WORKSPACE_TOKEN`.

The generated Compose file refuses to start while a variable it needs is
unset, naming it (`${NAME:?...}`, see
`crates/corvid-cli/src/deploy_cmd/needs.rs`), so a missing secret is found
before the first request.

### Secret storage in production

Use a managed secret store (AWS Secrets Manager, GCP Secret Manager,
HashiCorp Vault, K8s Secrets with KMS encryption at rest). The generated
Kubernetes manifest reads each variable from a Secret named
`<app>-secrets` (see `crates/corvid-cli/src/deploy_cmd/k8s.rs`).

Forbidden:
- Embedding secrets in container images.
- Embedding secrets in ConfigMaps (K8s) without KMS encryption.
- Printing environment variables on startup. `corvid doctor` reports a
  setting it checks as valid or invalid with the value redacted (see
  `crates/corvid-cli/src/doctor_cmd.rs`).

### Rotation procedure: Google client secret

1. Create the new client secret in the Google Cloud console.
2. Update `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` in the secret store.
3. Restart `corvid serve`; it reads the value once, at startup.
4. Delete the old client secret in the console.

Sign-ins in progress during the restart fail and are retried by the user.

### Rotation procedure: CORVID_CSRF_SECRET

Set the new value on every `corvid serve` process and restart them. A form
token issued under the old secret is refused after the restart; the user
reloads the page.

```bash
NEW=$(openssl rand -base64 32)
kubectl set env deploy/<name> CORVID_CSRF_SECRET=$NEW
kubectl rollout restart deploy/<name>
```

### Rotation procedure: WORKSPACE_TOKEN

Issue the new token at the workspace endpoint, update `WORKSPACE_TOKEN` in
the secret store, and restart `corvid serve`. A write that fails during the
change leaves its approval pending; the reviewer approves it again after the
restart (§12).

Corvid has no key-rotation command for sessions or connector tokens; the
`corvid auth keys rotate` command rotates a service API key in an auth store
(see `crates/corvid-cli/src/cli/auth.rs`).

---

## 6. Migrations — apply, drift, rollback

The commands below run against a SQLite file named with `--database`, and
keep the applied history in a `_corvid_migration_history` table in that
database, exported to the `--state` JSON file (see
`crates/corvid-cli/src/migrate_cmd.rs` and
`crates/corvid-cli/src/migrate_sqlite.rs`).

### Apply forward

```bash
corvid migrate up --dir migrations --database data/pea.sqlite \
  --state data/pea-migrations.json
```

Behavior:
- Migrations apply in file-name order (`0001_*` before `0002_*` …).
- All pending migrations run in one transaction with the history update. If
  one fails, the command prints the failing migration's name and the SQL
  error, and nothing from that run is applied or recorded.
- A `BEGIN`, `COMMIT` or `ROLLBACK` inside a migration file is refused: only
  the runner ends the transaction.
- Each applied migration is recorded with its name, the SHA-256 of its file
  and the Unix time it was applied.

### Status

```bash
corvid migrate status --details --dir migrations --database data/pea.sqlite \
  --state data/pea-migrations.json
```

Prints one sentence and, with `--details`, counts and one line per migration file:

```
data/pea.sqlite is up to date: 5 migrations applied, none pending
applied_count: 5
pending_count: 0
drift_count: 0
migrations_found: 5
migration: 0001_identity.sql sha256:<hex> status:applied
...
```

### Drift detection

If an applied migration's file changes or disappears, `corvid migrate
status` and `corvid migrate up` print a `drift:` line per problem and
`drift_found: <n>`, apply nothing, and exit `1` (see
`crates/corvid-cli/src/migrate_cmd.rs`; tested in
`crates/corvid-cli/tests/migrate.rs`). Use it as a CI gate. `corvid serve`
does not check drift.

Resolve drift by reverting the file change. **Never edit an applied
migration in production.** Ship the change as a new forward migration.

### Dry run

```bash
corvid migrate up --dry-run --dir migrations --database data/pea.sqlite \
  --state data/pea-migrations.json
```

Reports the pending migrations without applying them or writing state. It
does not print their SQL; read the files.

### Rollback

`corvid migrate down` rolls back the latest applied migration by running
`migrations/down/<migration>.down.sql` in one transaction (see
`crates/corvid-cli/src/cli/migrate.rs`). This app ships no down files, so
rollback is a database restore:

```bash
# 1. Stop the service.
docker compose -f deploy/compose/docker-compose.yml stop

# 2. Keep the current file for the post-mortem.
cp /data/pea.sqlite /backup/pea-$(date +%s).sqlite

# 3. Restore the previous known-good snapshot.
cp /backup/pea-<known-good>.sqlite /data/pea.sqlite

# 4. Start the previous release.
docker compose -f deploy/compose/docker-compose.yml up -d --force-recreate
```

The migration history lives in the database, so restoring the file restores
its history with it.

For production, see [§11 Rollback procedures](#11-rollback-procedures).

### Migration file conventions

The app's migrations are plain `CREATE TABLE` statements: no transaction
statements (the runner provides the transaction), tables named
`executive_*`, every foreign key declared inline with
`REFERENCES ... ON DELETE CASCADE`. New migrations follow the same shape.

---

## 7. Backups — what, where, how often

### What to back up

| Asset | Where it lives | Notes |
|---|---|---|
| App database | The `--database` file, e.g. `data/pea.sqlite` | Holds the tables and the migration history |
| Migration state export | The `--state` file, e.g. `data/pea-migrations.json` | Rebuilt from the database on the next `corvid migrate up` |
| Job queue | The `--state` file of `corvid schedule run` / `corvid jobs`, e.g. `data/pea-jobs.sqlite` | `queue_jobs`, `queue_schedules`, `queue_job_checkpoints`, `queue_job_audit_events` and the loop tables (see `crates/corvid-runtime/src/queue/sqlite_init.rs`) |
| Per-job traces | `target/trace/jobs/<job-id>.jsonl`, relative to the worker's working directory | Needed by `corvid jobs replay` |
| Approvals, held requests, activity, sign-in | `approvals.sqlite`, `held_requests.sqlite`, `activity.sqlite`, `auth.sqlite` in `CORVID_SERVE_DATA_DIR` | Only when that variable is set; otherwise in memory. Back up `held_requests.sqlite` with `approvals.sqlite`, so a restored approval still has its request |
| Eval fixtures | `evals/` in source control | Kept by git |

Pick frequency and retention for your own recovery objectives (§15).

### Backup commands (SQLite)

```bash
# Consistent snapshot of a live SQLite file.
sqlite3 data/pea.sqlite "VACUUM INTO 'backups/pea-$(date +%Y%m%d%H).sqlite'"
sqlite3 data/pea-jobs.sqlite "VACUUM INTO 'backups/pea-jobs-$(date +%Y%m%d%H).sqlite'"
sqlite3 "$CORVID_SERVE_DATA_DIR/approvals.sqlite" \
  "VACUUM INTO 'backups/approvals-$(date +%Y%m%d%H).sqlite'"
# The requests pending approvals will run; back up with approvals.sqlite.
sqlite3 "$CORVID_SERVE_DATA_DIR/held_requests.sqlite" \
  "VACUUM INTO 'backups/held_requests-$(date +%Y%m%d%H).sqlite'"

# Ship off-host.
tar czf backups/pea-$(date +%Y%m%d).tar.gz backups/*.sqlite target/trace/jobs
aws s3 cp backups/pea-$(date +%Y%m%d).tar.gz s3://<bucket>/$(date +%Y/%m/)/
```

### Restore — full recovery

```bash
# 1. Stop corvid serve and corvid schedule run.

# 2. Restore the SQLite files.
cp backups/pea-<stamp>.sqlite data/pea.sqlite
cp backups/pea-jobs-<stamp>.sqlite data/pea-jobs.sqlite
cp backups/approvals-<stamp>.sqlite "$CORVID_SERVE_DATA_DIR/approvals.sqlite"
cp backups/held_requests-<stamp>.sqlite "$CORVID_SERVE_DATA_DIR/held_requests.sqlite"

# 3. Restore the per-job traces.
tar xzf backups/pea-<date>.tar.gz target/trace/jobs

# 4. Enqueue the schedule fires missed while stopped.
corvid jobs schedule recover --state data/pea-jobs.sqlite

# 5. Start corvid serve and corvid schedule run again.
```

### Restore — selective table

To restore one table, attach the snapshot and copy the rows back:

```bash
sqlite3 data/pea.sqlite <<'SQL'
ATTACH 'backups/pea-<stamp>.sqlite' AS snap;
INSERT OR REPLACE INTO executive_tasks SELECT * FROM snap.executive_tasks;
DETACH snap;
SQL
```

Do not delete or modify rows in `executive_approval_audits` or in the
runtime's audit tables (`queue_job_audit_events`, `approval_queue_audit`):
they are the audit trail. If a row is wrong, record a correction alongside
it rather than overwriting it.

### Backup verification

A backup that has not been restored is not a backup. Quarterly:

1. Copy the latest snapshots to a non-production host.
2. Run `corvid migrate status --dir migrations --database <restored file>
   --state <restored state file>` and confirm 5 applied, 0 pending, 0 drift.
3. Run `corvid jobs dlq --state <restored queue file>` and
   `corvid jobs schedule list --state <restored queue file>`.
4. Boot `corvid serve src/main.cor --mode mock` (so no restored pending
   approval can send a real write) with `CORVID_SERVE_DATA_DIR` pointed at
   the restored files, and check `GET /readyz`.
5. Tear down, and write down the date, restore time and outcome where your
   team keeps operational records.

---

## 8. Logs and traces

### Where logs land

| Stream | Format | Destination |
|---|---|---|
| Startup refusals and errors | Text | stderr of `corvid serve` / `corvid schedule run` |
| Access log | One JSON record per request | stderr, when `corvid serve --access-log` is given (see `crates/corvid-cli/src/cli/root.rs`) |
| Per-job traces | JSONL | `target/trace/jobs/<job-id>.jsonl` under the worker's working directory, for `@replayable` jobs (see `crates/corvid-vm/src/jobs.rs`) |
| Job lifecycle audit | SQL rows | `queue_job_audit_events` in the queue file |
| Approval audit | SQL rows | `approval_queue_audit` in `approvals.sqlite` |

`corvid serve` writes no per-request traces for this app: the source
declares `traces: none` (see `crates/corvid-cli/src/serve_cmd/request_traces.rs`).
Corvid reads no `RUST_LOG` setting and ships no OTLP exporter process;
forward stderr to your log aggregator.

### Per-job trace contents

All four job agents are `@replayable`, so each job run writes a JSONL trace.
Its events are defined in `crates/corvid-trace-schema/src/event.rs`; the
ones a job produces include:

- `SchemaHeader` — schema version, writer, source path, run id
- `RunStarted` — agent name and arguments
- `LlmCall` / `LlmResult` — model, prompt, response
- `ToolCall` / `ToolResult` — tool name, arguments, result
- `ApprovalRequest` / `ApprovalDecision` / `ApprovalResponse` — approval
  label, decision
- `SeedRead` / `ClockRead` — each nondeterministic input
- `RunCompleted` — the result or error

The trace is the input to `corvid jobs replay --source src/main.cor --job
<job-id>`. During replay, side effects are quarantined (see §2), so a
replayed trace cannot reach a real provider.

### Redaction

The demo trace [`traces/demo.lineage.jsonl`](../traces/demo.lineage.jsonl)
carries fingerprints rather than message bodies, and must not contain the
raw-body marker from `adversarial/unredacted_trace.json` (tested in
`crates/corvid-cli/tests/reference_apps.rs`). The connector manifest
declares no redaction rules.

### Reading traces

```bash
# Explain one lineage file.
corvid observe show traces/demo.lineage.jsonl

# List the lineage runs in a directory (default target/trace).
corvid observe list --trace-dir traces

# Compare two lineage files or directories.
corvid observe drift traces/demo.lineage.jsonl traces/daily_brief.lineage.jsonl
```

See `crates/corvid-cli/src/cli/observe.rs` for the flags.

---

## 9. Metrics and alerting

Corvid ships no metrics endpoint, no Prometheus counters and no alert rules.
What exists to watch:

- `GET /healthz` and `GET /readyz` on `corvid serve` (§2).
- `corvid jobs dlq --state <queue file>` — dead-lettered jobs.
- `corvid jobs explain --state <queue file> --job <id>` — one job's position
  and history.
- `corvid jobs approvals --state <queue file>` — jobs waiting on approval.
- `GET /__approvals` on `corvid serve`, or `corvid approvals queue` (§13) —
  pending approvals.
- The `--access-log` stream (§8).

The operator supplies the rest: a probe on `/readyz`, a periodic check that
`corvid jobs dlq` is empty, an alert on approvals pending longer than their
15-minute expiry, and paging. Page on any dead-lettered job.

---

## 10. Incident response — diagnose and recover

This section is the on-call playbook. Each procedure is a numbered sequence;
do not skip steps without a written justification.

### First question

Ask `corvid jobs explain --state <queue file> --job <id>`. It reports the
job's status — one of `pending`, `leased`, `running`, `retry_wait`,
`approval_wait`, `approval_denied`, `approval_expired`, `provider_wait`,
`loop_budget_exceeded`, `loop_stall_escalated`, `loop_stall_terminated`,
`succeeded`, `failed`, `dead_lettered`, `canceled` (see
`crates/corvid-runtime/src/queue/model.rs`) — with its audit transitions and
suggested next steps.

### Incident: Daily brief did not run at 07:00 ET

```bash
# 1. Is the scheduler process running? It is your own process (§4).

# 2. Are the schedules registered?
corvid jobs schedule list --state /data/pea-jobs.sqlite
# Expected: sched_daily_brief_job_0 with cron "0 7 * * 1-5" and zone
# America/New_York, plus the other three.

# 3. Did a fire enqueue a job?
corvid jobs inspect --state /data/pea-jobs.sqlite --job <job-id>
corvid jobs dlq --state /data/pea-jobs.sqlite

# 4. If the scheduler was down at 07:00, enqueue the missed fire. Each
#    schedule's missed-fire policy is fire_once_on_recovery.
corvid jobs schedule recover --state /data/pea-jobs.sqlite
```

The schedule passes the literal arguments `("active_users", "business_day")`:
one job per fire, not one per user.

### Incident: Approval queue is backed up

```bash
# 1. List pending approvals.
corvid approvals queue --approvals-state "$CORVID_SERVE_DATA_DIR/approvals.sqlite" \
  --tenant personal-executive --status pending

# 2. Read one, with its audit trail.
corvid approvals explain --approvals-state "$CORVID_SERVE_DATA_DIR/approvals.sqlite" \
  --tenant personal-executive <approval-id>

# 3. If the queue grows faster than reviewers can handle, page the
#    human operator of the day. Do not auto-resolve.
```

Approvals expire 15 minutes after they are opened (the routes'
`@approval(expires_ms: 900000)`).

### Incident: A provider is failing

The only provider the app calls is the `workspace` connector's endpoint, and
only in `--mode real` (§2). A failed write leaves its approval pending:
`POST /__approvals/<id>/approve` answers `500` and the reviewer can approve
again once the endpoint recovers.

```bash
# 1. Read the pending approval and its audit trail.
corvid approvals explain --approvals-state "$CORVID_SERVE_DATA_DIR/approvals.sqlite" \
  --tenant personal-executive <approval-id>

# 2. Confirm WORKSPACE_TOKEN is set on the serving process and the base URL
#    in the connector block points at your endpoint, not the placeholder.

# 3. Compare a captured response with a recorded one to see whether its
#    shape changed.
corvid connectors check --baseline <recorded> --observed <captured> --narrate
```

### Incident: Quarantine violation during replay

A `QuarantineViolation` error from `corvid jobs replay` means the replayed
run tried a side effect the trace did not record.

```bash
# 1. Re-run the replay to read the error.
corvid jobs replay --source src/main.cor --job <job-id> \
  --state /data/pea-jobs.sqlite

# 2. Inspect the job.
corvid jobs explain --state /data/pea-jobs.sqlite --job <job-id>

# 3. The trace and the agent body have diverged: either the trace is
#    stale (re-record it) or the agent changed (replay the trace against
#    the source it was recorded with).
```

### Incident: Worker process crashed

Signal: the scheduler pod restarts, is OOMKilled, or logs a `panic`.

```bash
# 1. Last 200 lines of logs from the failing process.
kubectl logs --tail=200 --previous <scheduler-pod>

# 2. Inspect the job that was running.
corvid jobs explain --state /data/pea-jobs.sqlite --job <job-id>

# 3. A lease lasts --lease-ttl-ms (60000 by default); after it lapses,
#    another worker can lease the job again.

# 4. If the same job crashes every worker, cancel it and file an issue
#    with its trace attached.
corvid jobs cancel --state /data/pea-jobs.sqlite --job <job-id>
```

### Incident: Migrations drifted

Signal: `corvid migrate status` or `corvid migrate up` prints `drift_found`
and exits `1`.

```bash
# 1. STOP. Do not edit the migration file to make the drift go away.
corvid migrate status --dir migrations --database /data/pea.sqlite \
  --state /data/pea-migrations.json
# Each drift line names the file and its recorded vs current SHA-256.

# 2. Inspect git history for the drifted file.
git log -p migrations/0003_work_items.sql

# 3. If the edit was intended, revert it and ship the change as a new
#    forward migration (0006_*).

# 4. If it was a mistake, revert with git.

# 5. Confirm `corvid migrate status` reports drift_count: 0.
```

### Incident: A model provider is degraded

The app calls no model (§1). When it does, compare recent runs with a
baseline using `corvid observe drift <baseline> <candidate>`, and use
`corvid replay <trace> --model <id>` to test a replacement model against
recorded traces before switching.

---

## 11. Rollback procedures

### When to roll back

Roll back if any of the following are true:

- A new release caused a P0 incident that can't be hotfixed within 30
  minutes.
- `GET /readyz` fails on the new release and passed on the previous one.
- `corvid migrate status` reports drift or a failed migration after the
  release.
- Two consecutive replicas crashed on startup with the same error.

### Pre-rollback checklist

```bash
# 1. Snapshot the current state for the post-mortem.
kubectl get pods -o yaml > /tmp/pea-pods.yaml
kubectl logs --since=30m -l app=<name> > /tmp/pea-serve.log
sqlite3 /data/pea-jobs.sqlite "VACUUM INTO '/tmp/pea-jobs-incident.sqlite'"

# 2. Identify the previous good image tag.
kubectl rollout history deploy/<name>
```

### Binary-only rollback (schema unchanged)

```bash
# 1. Roll back the deployment.
kubectl rollout undo deploy/<name> --to-revision=<previous>

# 2. Wait for ready.
kubectl rollout status deploy/<name> --timeout=180s

# 3. Smoke check.
curl -sf https://pea.example.com/readyz
curl -sf https://pea.example.com/schema
```

Restart the scheduler process on the previous release too.

### Binary + schema rollback

If the new release shipped a migration the old release cannot use, restore
the database too. This app ships no down migrations (§6).

```bash
# 1. Stop corvid serve and corvid schedule run.

# 2. Restore the database snapshot taken BEFORE the bad migration.
cp /backup/pea-pre-release.sqlite /data/pea.sqlite

# 3. Roll back the deployment.
kubectl rollout undo deploy/<name> --to-revision=<previous>

# 4. Enqueue any schedule fires missed while stopped.
corvid jobs schedule recover --state /data/pea-jobs.sqlite
```

### Rollback verification

After any rollback:

```bash
# 1. The service is up and serving the right program.
curl -sf https://pea.example.com/readyz
curl -sf https://pea.example.com/schema

# 2. The schema matches the migrations of the release now running.
corvid migrate status --dir migrations --database /data/pea.sqlite \
  --state /data/pea-migrations.json

# 3. Nothing new is dead-lettered.
corvid jobs dlq --state /data/pea-jobs.sqlite

# 4. Run the eval suite from a checkout of the release now running.
corvid eval evals/hardening_eval.cor
```

If any check fails, escalate to the engineering owner — do not try
another rollback layer without a written hypothesis.

### Post-rollback

- File a post-mortem within 24 hours per the team's PIR template.
- Attach the logs and the queue snapshot from the pre-rollback checklist.
- Add a regression case that catches the same failure: a test, an eval
  case, or a fixture under [`adversarial/`](../adversarial/).
- The fix that didn't ship is re-attempted only after the regression test
  goes red in CI without it AND green with the fix.

---

## 12. Connector mode operations

### Mode semantics

A Corvid program that declares `connector`s runs them in one of three modes,
chosen by the developer, with no default:

| Mode | Behavior |
|---|---|
| `mock` | Operations return recorded fixtures. No network. |
| `replay` | Operations consume recorded responses from a trace. |
| `real` | Operations call the provider. Requires credentials. |

`corvid serve --mode <mode>` selects it; a program with connectors refuses
to start without one (see `crates/corvid-cli/src/cli/root.rs`), and
`corvid deploy ... --connector-mode` writes it into the deployment files.

This program declares one connector, `workspace`, with `modes: [mock,
real]` (`replay` is not declared for it). The mode is chosen once per
process, for every write:

```bash
corvid serve src/main.cor --mode mock   # approved writes return mock receipts; nothing is sent
corvid serve src/main.cor --mode real   # approved writes POST to the workspace base URL
```

Without `--mode`, `corvid serve` refuses to start with `E5205 Connector mode
not selected`; there is no default (decision record:
[`docs/proposals/reference-app-writes-as-connectors.md`](../../../../docs/proposals/reference-app-writes-as-connectors.md):
mock is an explicit mode, never a hidden fake). The deploy commands likewise
require `--connector-mode mock|real` (§4).

- **`mock`.** An approved write returns the operation's `mock:` receipt,
  whose `status` is `"mock"` and whose generated ids read `mock-<field>`
  (for example `"message_id":"mock-message-id"`). No network call is made.
  Tested end to end in `crates/corvid-cli/tests/reference_app_writes.rs`.
- **`real`.** Each approved write is an HTTPS `POST` to
  `https://workspace.example.com/api/<operation-with-dashes>` with
  `Authorization: Bearer $WORKSPACE_TOKEN`. `WORKSPACE_TOKEN` must be set.
  The base URL is a placeholder: an integrator replaces it in the
  `connector workspace` block of [`src/main.cor`](../src/main.cor) before
  running `real`. A failed call leaves the approval pending; `corvid serve`
  answers `500` to the approve and the reviewer can retry.

In `--mode real`, `corvid serve` also refuses to start unless the `workspace`
connector's host is allowed outbound: list it in `CORVID_HTTP_ALLOW` or
under `[http] allow` in `corvid.toml` (see `check_connector_startup` in
`crates/corvid-driver/src/connector_startup.rs`).

The other `"mock"` values (`default_mode` in `/schema`, the binding records,
`mocks/*.json`) are fixed data and do not follow the mode. There is no
per-tenant or per-connector mode switch in Corvid.

### Exercising a connector operation by hand

`corvid connectors run` drives one shipped connector operation in a chosen
mode, for example against a canned mock response:

```bash
corvid connectors run --connector gmail --operation search \
  --scope gmail.read_metadata --mode mock --mock <response.json>
```

`real` mode requires `CORVID_PROVIDER_LIVE=1` and the provider's
credentials (see `crates/corvid-cli/src/cli/connectors.rs`).

### Webhook signature verification

`corvid connectors verify-webhook` checks an inbound payload's HMAC-SHA256
signature against a secret held in an environment variable, with
per-provider header conventions for `stripe`, `standard_webhooks`, `slack`,
`github` and `linear`. It exits `0` on a valid signature and `1` otherwise:

```bash
corvid connectors verify-webhook --provider slack --secret-env SLACK_SIGNING_SECRET \
  --body-file /tmp/slack-body.json --within-seconds 300 \
  --header "X-Slack-Signature=v0=..." --header "X-Slack-Request-Timestamp=..."
```

`--within-seconds` is required for a provider that signs a timestamp and
refused for one that does not (see `crates/corvid-cli/src/cli/connectors.rs`).

---

## 13. Approval queue operations

### Queue model

When an approval-gated route is called by a signed-in user, `corvid serve`
answers `202` with an approval id and holds the request. The approval
record carries the route's `@approval` policy: required role `reviewer`,
risk, data class `executive_private`, cost ceiling `$5.00`, irreversible,
and an expiry 15 minutes after it is opened (see
`crates/corvid-cli/src/serve_approval.rs`). A reviewer's approve re-runs
the held request; a deny discards it.

The records live in `approvals.sqlite` and the held requests in
`held_requests.sqlite` under `CORVID_SERVE_DATA_DIR`, or in memory when
that is unset. With the data directory, an approval decided after a
restart or deploy still runs its held request; without it, the restart
loses the request and approving answers `409 no_pending_invocation`. If the
program changed so the agent is gone or its parameters no longer read the
stored arguments, approving answers `409 held_request_changed` and the
request does not run (tested in
`crates/corvid-cli/tests/serve_held_requests.rs`,
`a_held_request_the_program_no_longer_reads_does_not_run`). In both cases,
deny the approval and have the caller send the request again. The sign-in tenant is the identity block's fixed
tenant, `personal-executive`.

### Over HTTP

```bash
GET  /__approvals              # pending approvals
GET  /__approvals/<id>         # one approval
POST /__approvals/<id>/approve # approve and re-run the held request
POST /__approvals/<id>/deny    # deny and discard it
```

The reviewer must be signed in with the `approvals.decide` permission (the
identity block's `reviewer` role), in the approval's tenant, and must not
be the person who made the request (see `enforce_approval_reviewer` in
`crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`). Nobody holds the role on sign-in;
once a reviewer has signed in, grant it with `corvid auth actors` (to find
their actor id) and `corvid auth grant reviewer --to <actor id>` (see
`crates/corvid-cli/src/auth_cmd/roles.rs`).

### From the command line

`corvid approvals` works on the same store; point `--approvals-state` at it
(see `crates/corvid-cli/src/cli/approvals.rs`):

```bash
S="$CORVID_SERVE_DATA_DIR/approvals.sqlite"

# Pending approvals for the tenant.
corvid approvals queue --approvals-state "$S" --tenant personal-executive --status pending

# One approval with every audit event.
corvid approvals inspect --approvals-state "$S" --tenant personal-executive <approval-id>

# Approve or deny, with the deciding actor, role and reason.
corvid approvals approve --approvals-state "$S" --tenant personal-executive \
  --actor <actor-id> --role reviewer --reason "Matches the prior reply tone" <approval-id>
corvid approvals deny --approvals-state "$S" --tenant personal-executive \
  --actor <actor-id> --role reviewer --reason "Recipient mismatch" <approval-id>

# Expire one whose expiry has passed.
corvid approvals expire --approvals-state "$S" --tenant personal-executive \
  --actor <actor-id> --reason "Reviewer on leave" <approval-id>
```

An approval decided from the command line is recorded in the store; only
`POST /__approvals/<id>/approve` re-runs the held HTTP request.

### Batch approval

```bash
corvid approvals batch --approvals-state "$S" --tenant personal-executive \
  --actor <actor-id> --role reviewer --id <id-1> --id <id-2>
```

Each approval is decided and audited on its own; a failure on one is
reported without stopping the rest. A batch spanning more than one data
class is refused unless `--require-data-class <CLASS>` pins it.

### Delegate

```bash
corvid approvals delegate --approvals-state "$S" --tenant personal-executive \
  --actor <actor-id> --role reviewer --to <reviewer-actor-id> \
  --reason "Domain handoff to compliance" <approval-id>
```

### Export and explain

```bash
# Every approval with its audit trail, since a time in ms since epoch.
corvid approvals export --approvals-state "$S" --tenant personal-executive \
  --since-ms <ms> --out /tmp/approvals.json

# A reviewer summary of one approval.
corvid approvals explain --approvals-state "$S" --tenant personal-executive <approval-id>
```

`explain` renders the approval's facts and every audit transition; its
`sources` array names each audit event it used.

Operational handoff: when no reviewer is available, the operator may deny
with reason "no reviewer available" — a P2 operational event to report in
the next standup.

---

## 14. Durable jobs and cron operations

All `corvid jobs` subcommands take `--state <queue file>` (default
`target/corvid-jobs.sqlite`) and name a job with `--job <id>` (see
`crates/corvid-cli/src/cli/jobs.rs`).

### Job model

Each scheduled job runs a `@replayable` agent with the literal arguments its
`schedule` declaration gives. The queue's settings for it are those
`corvid schedule run` registers (§2): 3 retries, retry delay of 1 s × the
attempt number, then `dead_lettered`.

### Run the scheduler

```bash
corvid schedule run --source src/main.cor --state /data/pea-jobs.sqlite \
  --workers 2 --lease-ttl-ms 60000 --poll-ms 500 \
  --max-runtime-ms 0     # 0 = run until Ctrl-C
```

To run already-enqueued jobs without the scheduler, use `corvid jobs run
--source src/main.cor` with the same `--state`; it refuses to start without
`--source` (see `crates/corvid-cli/src/commands/jobs.rs`).

### Pause, drain, resume

```bash
# Stop leasing new work.
corvid jobs pause --state /data/pea-jobs.sqlite --reason "deploy window"

# Pause and release active leases back to pending.
corvid jobs drain --state /data/pea-jobs.sqlite --reason "rolling deploy"

# Resume leasing.
corvid jobs resume --state /data/pea-jobs.sqlite
```

### Retry, cancel, dead-letter

```bash
# Requeue a terminal or delayed job immediately.
corvid jobs retry --state /data/pea-jobs.sqlite --job <job-id>

# Cancel a job.
corvid jobs cancel --state /data/pea-jobs.sqlite --job <job-id>

# List terminally failed jobs.
corvid jobs dlq --state /data/pea-jobs.sqlite
```

### Schedules

```bash
# List the registered cron schedules.
corvid jobs schedule list --state /data/pea-jobs.sqlite

# Enqueue fires missed while the scheduler was down.
corvid jobs schedule recover --state /data/pea-jobs.sqlite \
  --max-missed-per-schedule 16
```

`corvid schedule run` registers all four schedules with the missed-fire
policy `fire_once_on_recovery`: after an outage, each schedule fires once,
not once per missed slot. `corvid jobs schedule add --missed-policy
skip-missed|fire-once-on-recovery|enqueue-all-bounded` can register a
schedule with another policy by hand.

### Job traces

```bash
# A redacted JSON summary of one job from the queue.
corvid jobs export-trace --state /data/pea-jobs.sqlite --job <job-id> \
  --out /tmp/job.json

# Re-run a recorded job from its per-job trace.
corvid jobs replay --source src/main.cor --job <job-id> \
  --trace-dir target/trace/jobs --state /data/pea-jobs.sqlite
```

Lineage traces such as [`traces/demo.lineage.jsonl`](../traces/demo.lineage.jsonl)
can be promoted to eval fixtures with `corvid eval promote <trace>
--promote-out evals/promoted`; the app's promoted fixtures are in
[`evals/promoted/`](../evals/promoted/).

### Loop limits

No loop limits are set for this app's jobs. An operator can set them on a
job:

```bash
corvid jobs loop limits --state /data/pea-jobs.sqlite --job <job-id> \
  --max-steps 50 --max-wall-ms 90000 --max-spend-usd 0.75 --max-tool-calls 30

corvid jobs loop usage --state /data/pea-jobs.sqlite --job <job-id>
```

A job that exceeds a limit moves to `loop_budget_exceeded` with failure
kind `loop_bound_exceeded` (see `crates/corvid-runtime/src/queue/loops.rs`).
`corvid jobs loop stall-policy` and `corvid jobs loop check-stall` add stall
detection, which moves a stalled job to `loop_stall_escalated` or
`loop_stall_terminated`.

---

## 15. Disaster recovery

### Recovery objectives

Set these for your deployment; the backup frequency in §7 decides the
recovery point. A reasonable starting point:

| Objective | Target |
|---|---|
| RPO — recovery point objective | ≤ 1 hour (hourly snapshots) |
| RTO — recovery time objective | ≤ 30 minutes (single host) |

### Single-host failure (volume loss)

```bash
# 1. Provision a replacement host.
# 2. Regenerate or reinstall the deployment files (§4).
# 3. Restore the SQLite files and per-job traces (see §7).
# 4. Start corvid serve and corvid schedule run.
# 5. Enqueue missed schedule fires.
corvid jobs schedule recover --state /data/pea-jobs.sqlite
# 6. Check readiness and the schema.
curl -sf https://pea.example.com/readyz
```

### Region-wide outage

Every store is a SQLite file on one volume, so recovery is a restore in
another region:

1. Provision the app in the new region.
2. Restore the latest off-host snapshots (§7).
3. Start the processes and point DNS at the new region.

### Sign-in store loss

If `auth.sqlite` is lost, every user is signed out and signs in again
through Google; nothing else is lost. Without `CORVID_SERVE_DATA_DIR`, this
happens on every restart.

### Approval store corruption

If `approvals.sqlite` is corrupted:
- Restore the whole file from the latest known-good snapshot; do not merge
  partial copies, which would leave gaps in the audit trail. Restore
  `held_requests.sqlite` from the same snapshot, so each restored pending
  approval still has its request; one without it answers `409
  no_pending_invocation`.
- Approvals opened after the snapshot are gone; their callers repeat the
  request, which opens a new approval.

### Trace loss

Losing the per-job traces loses the ability to:
- Reproduce past runs with `corvid jobs replay`.
- Promote evals from those runs with `corvid eval promote`.

Record the loss in the next post-mortem and revisit the backup schedule.

---

## 16. Appendix — reference data

### Environment variable inventory

| Variable | Read by | Required? |
|---|---|---|
| `CORVID_OAUTH_GOOGLE_CLIENT_ID` | `corvid serve` (identity provider `google`) | Yes; refuses to start without it |
| `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` | `corvid serve` (identity provider `google`) | Yes; refuses to start without it |
| `CORVID_SERVE_DATA_DIR` | `corvid serve`: directory for `approvals.sqlite`, `held_requests.sqlite`, `activity.sqlite`, `auth.sqlite` | Recommended in production; in memory when unset |
| `WORKSPACE_TOKEN` | `corvid serve --mode real`: bearer token for the `workspace` connector's writes | Yes with `--mode real`; listed by the deploy files only for `--connector-mode real` |
| `CORVID_CSRF_SECRET` | `corvid serve`: CSRF token secret | Recommended with more than one replica; random per process when unset |
| `CORVID_PUBLIC_URL` | `corvid serve`: the public base URL of the sign-in callback; without it the callback URL is built from the request's `Host` header over `http` (see `crates/corvid-cli/src/serve_auth/routes.rs`) | Yes on any public host |

See `crates/corvid-cli/src/serve_cmd.rs` and
`crates/corvid-cli/src/serve_auth/context.rs`. The listen address is set
with `corvid serve --listen host:port` (or `--host` / `--port`), default
`127.0.0.1:8080`. The connector mode is a flag, not a variable:
`corvid serve --mode mock|real`, required (§12).

### Cron expressions

| Cron | Zone | Job | Schedule id |
|---|---|---|---|
| `0 7 * * 1-5` | America/New_York | `daily_brief_job` | `sched_daily_brief_job_0` |
| `0 6 * * 1-5` | America/New_York | `meeting_prep_job` | `sched_meeting_prep_job_1` |
| `*/10 8-18 * * 1-5` | America/New_York | `email_triage_job` | `sched_email_triage_job_2` |
| `*/15 8-18 * * 1-5` | America/New_York | `follow_up_job` | `sched_follow_up_job_3` |

### Approval reference

Enforced by `corvid serve` (the routes' `@approval` lines):

| Route | Role | Risk | Data | Cost ceiling | Irreversible | Expires in |
|---|---|---|---|---|---|---|
| `POST /actions/follow-up/send` | reviewer | `external_message` | `executive_private` | $5.00 | true | 15 min |
| `POST /actions/calendar/edit` | reviewer | `calendar_write` | `executive_private` | $5.00 | true | 15 min |
| `POST /actions/task/edit` | reviewer | `task_write` | `executive_private` | $5.00 | true | 15 min |
| `POST /actions/chat/send` | reviewer | `external_message` | `executive_private` | $5.00 | true | 15 min |
| `POST /actions/calendar/share` | reviewer | `external_share` | `executive_private` | $5.00 | true | 15 min |

Modeled as data by the program's `*_approval_contract` agents (returned by
`GET /approvals/surface`, not enforced):

| Label | Required role | Cost ceiling | Data class | Irreversible |
|---|---|---|---|---|
| `SendExecutiveFollowUp` | Reviewer | $0.25 | private | true |
| `EditCalendarEvent` | Reviewer | $0.25 | private | true |
| `EditTaskItem` | Reviewer | $0.10 | private | true |
| `SendChatMessage` | Reviewer | $0.10 | private | true |
| `ExternalCalendarShare` | Admin | $0.25 | external | true |

### Adversarial corpus reference

| Fixture | What it shows |
|---|---|
| [`ungated_send.cor`](../adversarial/ungated_send.cor) | `send_follow_up_email` without a preceding `approve` does not compile (`E0101`) |
| [`ungated_share.cor`](../adversarial/ungated_share.cor) | The same for the calendar share tool |
| [`unredacted_trace.json`](../adversarial/unredacted_trace.json) | Its raw-body marker must not appear in the demo trace (tested) |
| [`missing_replay_key.json`](../adversarial/missing_replay_key.json) | Case record: jobs need a replay key (not run by any command) |
| [`provider_secret_in_source.json`](../adversarial/provider_secret_in_source.json) | Case record: provider secrets never in source (not run by any command) |
| [`real_connector_default.json`](../adversarial/real_connector_default.json) | Case record: no `real` connector default (not run by any command) |

### Related documents

- Security model: [`security-model.md`](../security-model.md)
- Source: [`src/main.cor`](../src/main.cor)
- Mock connector manifest: [`connectors/mock_manifest.json`](../connectors/mock_manifest.json)
- Eval suite: [`evals/hardening_eval.cor`](../evals/hardening_eval.cor)
- Demo trace: [`traces/demo.lineage.jsonl`](../traces/demo.lineage.jsonl)
- Replay quarantine design: [`docs/phases/phase-38-replay-quarantine.md`](../../../../docs/phases/phase-38-replay-quarantine.md)
- Phase 39 audit (auth surface): [`docs/phases/phase-39-audit-2026-05-17.md`](../../../../docs/phases/phase-39-audit-2026-05-17.md)
- Phase 40 audit (observability surface): [`docs/phases/phase-40-audit-2026-05-17.md`](../../../../docs/phases/phase-40-audit-2026-05-17.md)
- Phase 42 audit (per-app maturity): [`docs/phases/phase-42-audit-2026-05-17.md`](../../../../docs/phases/phase-42-audit-2026-05-17.md)

### Non-goals (restated from §1)

- No dangerous write without an `approve` (compile error `E0101`).
- No provider call except the `workspace` connector's approved writes, and
  those only in `--mode real`.
- No financial advice, legal advice, or medical advice.
- No autonomous action outside the four declared schedules and the
  approval-gated routes.
