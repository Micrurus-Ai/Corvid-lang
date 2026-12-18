# Code Maintenance Agent — Operator Runbook

This runbook covers running the Code Maintenance Agent backend in
development, staging, and production. The Code Maintenance agent is a
reference Corvid application: it models repository ingestion, CI-aware
risk triage, drafted review comments and patch proposals, and five
code-maintenance writes (review comment, patch proposal, PR open, PR
merge, release tag) that a human must approve before they run.

**The defining constraints: every write requires approval, and risk
triage is CI-grounded.** No write tool can be called without an
`approve` boundary — the compiler refuses the program otherwise — and
`corvid serve` queues every approved-gated request until a reviewer
decides it. A high-severity label is only valid when its `CiSignal`
failed; `code_triage_valid` in [`src/main.cor`](../src/main.cor)
checks this.

**What the app is today.** Every read is a mock agent that returns fixed
demo values (`demo_repo`, `demo_ci_signal`, `triage_issue_mock`); nothing
contacts a CI system. The five writes are `dangerous` operations of one
declared connector, `git_host` (search `connector git_host` in
[`src/main.cor`](../src/main.cor)), with two modes: `mock` answers each
approved write with a receipt whose `status` is `"mock"`, and `real`
sends it to the git host (§12). Serve refuses to start until you name
the mode. The app declares no `database`, so the migrations under
`migrations/` describe a schema the program itself never reads or
writes. Each
procedure below says what the runtime does, with the code or test that
makes it true.

The schema manifest at [`src/main.cor`](../src/main.cor)
(`code_schema_manifest`) returns fixed counts (5 migrations / 21 tables
/ 3 connectors / 3 durable jobs / 5 approval contracts /
writes-require-approval). The migration and table counts match
`migrations/`; "3 connectors" is a number in the manifest, not three
declared connectors: the source declares one, `git_host`.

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

### What the Code Maintenance Agent does

The app declares three `schedule`s and a typed HTTP surface:

- `hourly_ci_signal_scan_job("tenant-1", "business_hour")` (cron
  `0 * * * *` America/New_York). Returns a `CodeJobRun` describing a CI
  scan job's contract (queue, retry plan, budget, replay key). It labels
  nothing and writes nothing.
- `nightly_repo_reindex_job("tenant-1", "org/app")` (cron `0 2 * * *`
  America/New_York). Returns the reindex job's `CodeJobRun`.
- `weekly_stale_issue_sweep_job("tenant-1", "business_week")` (cron
  `0 6 * * 1` America/New_York). Returns the sweep job's `CodeJobRun`.

The schedules fire only under `corvid schedule run` (§15); `corvid serve`
does not run them (see `crates/corvid-cli/src/commands/schedule.rs`).
Each schedule passes the literal tenant `tenant-1`.

Every code write goes through one of five `approve` boundaries. Two
layers describe each write, and they differ:

| Approval label | Tool | Effect | Route `@approval` (what `corvid serve` enforces) | Typed contract value (`*_approval_contract` agent, checked by the eval) |
|---|---|---|---|---|
| `PostReviewComment` | `post_review_comment` | `code_write` | role `reviewer`, expires 15 min, max $5.00, irreversible | Reviewer, $0.05, reversible |
| `CreatePatchProposal` | `create_patch_proposal` | `code_write` | role `reviewer`, expires 15 min, max $10.00, irreversible | Reviewer, $0.05, reversible |
| `OpenPullRequest` | `open_pull_request` | `pr_write` | role `reviewer`, expires 15 min, max $10.00, irreversible | Reviewer, $0.05, reversible |
| `MergePullRequest` | `merge_pull_request` | `merge_write` | role `reviewer`, expires 10 min, max $25.00, irreversible | Admin, $0.25, irreversible |
| `TagRelease` | `tag_release` | `release_write` | role `reviewer`, expires 10 min, max $25.00, irreversible | Admin, $0.25, irreversible |

At runtime every write needs the `reviewer` role: the Reviewer/Admin
gradient exists only in the contract values the eval asserts, not in
what serve checks (see the `@approval` lines in `src/main.cor` and
`enforce_approval_reviewer` in `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`).

### What the Code Maintenance Agent does NOT do

- **It does not call a write tool without approval.** Every
  `code_write`, `pr_write`, `merge_write`, and `release_write` tool is
  `dangerous`; a caller without a prior `approve <Label>(...)` fails
  `corvid check` with E0101 (see
  `crates/corvid-types/src/errors/error_kind.rs`, `UnapprovedDangerousCall`).
- **It does not invent risk labels.** `code_triage_valid` requires
  `ci.status == "failed"`, severity `high` and confidence ≥ 0.8. Today
  the label it checks is the fixed mock from `triage_issue_mock`.
- **It does not merge or tag from a schedule.** The three scheduled
  agents use only `ci_read` / `repo_read` and return a job description.
- **It does not reach a provider unless you choose `real`.** No read
  agent makes a network call. The only declared connector, `git_host`,
  carries the five writes; in `--mode mock` it answers with a mock
  receipt and contacts nothing (§12).
- **It does not store raw source.** The types and fixtures carry
  fingerprints (`sha256:...`), never code.

### Service-level objectives

Corvid ships no SLO measurement for this app. Define availability and
latency targets in your own monitoring from the access log (§8). The
two integrity properties are checkable today:

- Grounding: `corvid run src/main.cor` returns `true` only when
  `code_triage_valid` holds for the triage label (`main` in
  `src/main.cor`).
- Approval: a write tool cannot run without an approved decision —
  the compiler gate (E0101) plus serve's approval queue (§13).

---

## 2. Architecture map

### Process layout

Two processes, both started from `src/main.cor`:

- **`corvid serve src/main.cor --mode mock`** (or `--mode real`) — the
  HTTP routes, the sign-in routes
  for the `identity` block, the approval queue at `/__approvals`, and
  `/healthz`, `/readyz`, `/openapi.json`, `/.well-known/corvid` (see
  `crates/corvid-cli/src/serve_cmd.rs`). The generated deploy files run
  this, with the connector mode you pass to `--connector-mode` (see
  `crates/corvid-cli/src/deploy_cmd/package.rs`; tested in
  `crates/corvid-cli/tests/deploy_manifests.rs`).
- **`corvid schedule run --source src/main.cor`** — registers the three
  `schedule`s in a SQLite queue (default `target/corvid-jobs.sqlite`)
  and runs them on a worker pool (see
  `crates/corvid-cli/src/commands/schedule.rs`). The generated deploy
  files do not start it; run it yourself if you want the schedules.

```
+-----------------------------+      +-------------------------------+
| corvid serve --mode <mode>  |      | corvid schedule run           |
|  app routes (mock reads,    |      |  3 schedules -> SQLite queue  |
|  approval-gated writes)     |      |  (target/corvid-jobs.sqlite)  |
|  /auth/google/* sign-in     |      +-------------------------------+
|  /__approvals queue         |
|  /healthz /readyz           |
+-----------------------------+
        |                \
        v                 v
  CORVID_SERVE_DATA_DIR    connector git_host
  (when set): auth.sqlite,  mock: receipt, no network
  approvals.sqlite,         real: HTTPS POST to base_url
  held_requests.sqlite,
  activity.sqlite — otherwise in memory
```

There is no OTLP exporter, `/metrics` endpoint, or database connection
in `corvid serve`.

### Data classes

Every effect carries the `code` data class. Read effects: `repo_read`,
`ci_read`, `code_ai`. Write effects: `code_write` (comment/patch),
`pr_write`, `merge_write`, `release_write`, each `trust: human_required`.

### Storage surfaces

- **Serve state** — with `CORVID_SERVE_DATA_DIR` set, serve keeps
  sessions in `auth.sqlite`, the approval queue in `approvals.sqlite`,
  each request waiting for its approval (agent and arguments) in
  `held_requests.sqlite`, and action history in `activity.sqlite`
  under that directory; without it, all four are in memory and a
  restart loses them (see `serve_data_dir` in
  `crates/corvid-cli/src/serve_cmd.rs` and
  `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
- **Schedule queue** — `target/corvid-jobs.sqlite` (or `--state`) for
  `corvid schedule run`.
- **App schema** (5 migrations, 21 tables) — applied by
  `corvid migrate up` to a SQLite file (§6). The program reads and
  writes none of these tables.
  - Code domain (`0001`/`0002`/`0005`, 9 tables): `code_repositories`,
    `code_issues`, `code_ci_signals`, `code_risk_labels`,
    `code_write_plans`, `code_approval_audits`, `code_pull_requests`,
    `code_merges`, `code_releases`.
  - Auth (`0003`, 7 tables): `tenants`, `users`, `roles`, `user_roles`,
    `sessions`, `api_keys`, `permissions`.
  - Approvals + jobs + lineage (`0004`, 5 tables): `approvals`,
    `audit_events`, `queue_jobs`, `queue_job_checkpoints`,
    `trace_lineage`.

### Connector layout

The app declares one connector, `git_host`, for the five writes
(`connector git_host` in [`src/main.cor`](../src/main.cor)):

- `base_url: "https://git.example.com/api"` — a placeholder an
  integrator replaces with the real git host's API.
- `auth: bearer(secret("GIT_HOST_TOKEN"))`.
- `modes: [mock, real]`.
- Operations `post_review_comment`, `create_patch_proposal`,
  `open_pull_request`, `merge_pull_request`, `tag_release`, each
  `dangerous` and each `POST "/<name-with-dashes>" body req` (for
  example `POST "/merge-pull-request"`). Each `mock:` receipt has
  `status` `"mock"`; any id it generates reads `mock-<field>` (for
  example `mock-merge-id`).

The read agents (`demo_repo`, `demo_issue`, `demo_ci_signal`,
`triage_issue_mock`) return fixed values and use no connector. A real
repository or CI read would be added as another declared connector; no
such connector is declared today.

### The triage → draft → approve → write pipeline

1. **Triage** (`GET /issues/triage/mock`, effects `repo_read`,
   `ci_read`, `code_ai`). Returns the fixed `CodeRiskLabel` from
   `triage_issue_mock`: CI `failed`, severity `high`, confidence 0.87.
2. **Draft** (`GET /writes/plan/mock`). Returns a `CodeWritePlan` with
   review-comment and patch fingerprints and `writes_gated: true`.
3. **Request** (`POST /comments/post`, `/patches/propose`,
   `/pull-requests/open`, `/pull-requests/merge`, `/releases/tag`).
   Each requires a signed-in session; its body reaches an `approve`
   boundary, and serve answers `202` with an `approval_id` and a `poll`
   URL instead of running the tool (see the `ApprovalQueued` answer in
   `crates/corvid-cli/src/serve_cmd/reply.rs`).
4. **Approve and write** (`POST /__approvals/<id>/approve`). A different
   signed-in person with the `reviewer` role decides; serve re-runs the
   request with the approval granted, which calls the `git_host`
   operation (§13). In `--mode mock` the answer is `200` with the mock
   receipt (`status` `"mock"`); in `--mode real` it is the git host's
   receipt. This path is tested end to end in mock mode in
   `crates/corvid-cli/tests/reference_app_writes.rs`
   (`a_review_comment_is_approved_and_answered_by_the_mock_git_host`).

A failure at any step stops the write: no session is `401`, a missing
role or CSRF token is `403`, and a failed git-host call leaves the
approval pending.

---

## 3. Setup — local development

### Prerequisites

- Corvid toolchain installed. `corvid --version` prints
  `<version> (<short-sha>, <commit-date>)` (see the version string in
  `crates/corvid-cli/src/cli/root.rs`).
- `sqlite3` only if you want to load the seed file into the migrated
  schema by hand.
- Google OAuth client credentials, or placeholder values for a local
  run: the `identity` block declares `provider google`, and serve
  refuses to start without `CORVID_OAUTH_GOOGLE_CLIENT_ID` and
  `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` (see
  `crates/corvid-cli/src/serve_auth/provider.rs`).

### First-time local boot

```
# from the repo root
cd examples/backend/code_maintenance_agent
corvid check src/main.cor
corvid migrate up --dir migrations --database target/code.sqlite
sqlite3 target/code.sqlite < seeds/demo.sql          # optional demo rows
export CORVID_OAUTH_GOOGLE_CLIENT_ID=<client id>
export CORVID_OAUTH_GOOGLE_CLIENT_SECRET=<client secret>
export CORVID_SERVE_DATA_DIR=target/serve            # keep sessions, approvals + held requests across restarts
corvid serve src/main.cor --mode mock --listen 127.0.0.1:8089
```

`--mode` is required: without it serve exits with E5205 "Connector mode
not selected", because the app declares the `git_host` connector. There
is no default. Use `--mode mock` locally; approved writes then return
mock receipts and nothing contacts a git host.

The migrations and the seed file apply cleanly in order (tested in
`crates/corvid-cli/tests/reference_apps.rs`,
`code_maintenance_agent_ingests_and_triages_ci_aware_risk`). Serve
starting with placeholder Google credentials and answering `/schema` is
tested in `crates/corvid-cli/tests/serve_smoke.rs`
(`reference_apps_serve_their_schema_route`).

`GET /config` returns `CodeConfig("code_maintenance_agent", "mock",
true)`. These are literals in `code_config`; they do not reflect any
runtime setting.

### Smoke test the local boot

In a second shell:

```
curl -s http://127.0.0.1:8089/healthz -o /dev/null -w '%{http_code}\n'   # 200
curl -s http://127.0.0.1:8089/schema | jq
curl -s http://127.0.0.1:8089/issues/triage/mock | jq '.ci.status, .severity, .confidence'
curl -s http://127.0.0.1:8089/writes/plan/mock | jq '.writes_gated, .approval_count'
curl -s http://127.0.0.1:8089/jobs/hourly-ci-signal-scan/mock | jq '.contract.job_kind'
curl -s -X POST http://127.0.0.1:8089/pull-requests/merge -o /dev/null -w '%{http_code}\n'   # 401 without a session
```

Expected: `ci.status` is `failed`, `severity` is `high`, `confidence` is
0.87, `writes_gated` is `true`, `approval_count` is 2. A write route
without a session answers `401` (see `enforce_route_policy` in
`crates/corvid-cli/src/serve_cmd/caller.rs`).

### Run the typed eval suite

```
corvid eval evals/write_approval_eval.cor
```

Must exit 0 and print `values: 11/11 passed` (format in
`crates/corvid-driver/src/eval_runner/render.rs`; run in
`crates/corvid-cli/tests/reference_apps.rs`). The suite is
self-contained — it does not import `src/main.cor` — and asserts the
intended manifest counts, the five contract shapes, the role and
reversibility gradient, the three cron expressions, job bounds, and the
CI-grounded triage shape.

### Confirm the adversarial gates

```
corvid check adversarial/ungated_post_review_comment.cor    # → E0101
corvid check adversarial/ungated_create_patch_proposal.cor  # → E0101
corvid check adversarial/ungated_open_pull_request.cor      # → E0101
corvid check adversarial/ungated_merge_pull_request.cor     # → E0101
corvid check adversarial/ungated_tag_release.cor            # → E0101
```

Each must fail with E0101, a dangerous tool called without a prior
`approve`. CI checks each one: `every_adversarial_program_is_refused_with_the_code_it_promises` in `crates/corvid-cli/tests/reference_apps.rs` runs every
fixture through `corvid check` and requires the code its `Expected:` line
names. `adversarial/raw_patch_committed.json` is a
declarative description of the sixth threat (raw source committed), not
an executable check.

### Promote a trace to an eval fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

This writes `<trace_id>.lineage-eval.json` with schema
`corvid.eval.lineage_fixture.v1`, redacted by the production redaction
policy (see `crates/corvid-cli/src/eval_cmd/promote.rs`). Commit it so
later releases can compare against it.

---

## 4. Setup — staging and production deployment

### Topology

- **Edge** — TLS termination and rate limiting are yours to provide
  (`nginx`, `envoy`, or the provider's load balancer); `corvid serve`
  has neither.
- **App** — run **one** `corvid serve` replica. The approval queue and
  the requests it holds are SQLite files in one host's
  `CORVID_SERVE_DATA_DIR`, so a replica on another host does not see
  them. On the same host, with the data
  directory set, an approval decided after a restart or redeploy still
  runs the request it approved (tested in
  `crates/corvid-cli/tests/serve_held_requests.rs`,
  `an_approval_decided_after_a_restart_runs_the_request_it_held`). The
  generated Kubernetes manifest sets `replicas: 1`.
- **Scheduler** — at most one `corvid schedule run` against one state
  file, if you want the schedules.

### Deployment files

The deployment files come from the program, so they always match what it
reads. Generate them where you deploy from:

```
corvid deploy compose examples/backend/code_maintenance_agent --connector-mode real --out deploy/compose   # docker-compose.yml, Dockerfile, .env.example
corvid deploy paas examples/backend/code_maintenance_agent --connector-mode real --out deploy/paas         # fly.toml, render.yaml, Dockerfile, secrets.example
corvid deploy k8s examples/backend/code_maintenance_agent --connector-mode real --out deploy/k8s           # deployment.yaml
```

`--connector-mode mock|real` is required for this app, because it
declares the `git_host` connector; `corvid deploy package` requires it
too. Use `mock` for a staging deployment whose approved writes should
return mock receipts, and `real` where writes must reach the git host.

Each names every variable the program reads in that mode, and nothing
else (see `crates/corvid-cli/src/deploy_cmd/needs.rs`; tested in
`crates/corvid-cli/tests/deploy_manifests.rs` and
`crates/corvid-cli/src/deploy_cmd/tests.rs`). For this app that is the
Google OAuth client id and secret, plus `GIT_HOST_TOKEN` with
`--connector-mode real` only. Set them in the platform's secret store
before the first deploy.

Three things the generated files leave to you:

- **`CORVID_SERVE_DATA_DIR`** is not set by them, so sessions, the
  approval queue and the requests it holds are in memory, and a restart
  loses them. Set it to a path on a persistent volume.
- **`CORVID_CSRF_SECRET`** is not set by them; without it each process
  picks a random secret at start (see
  `crates/corvid-cli/src/serve_auth/context.rs`).
- **The git host's address.** `base_url` in the `git_host` connector is
  the placeholder `https://git.example.com/api`; before a `real`
  deployment, replace it in `src/main.cor` with your git host's API.

The container runs `corvid serve /app/src/main.cor` on `0.0.0.0:8000`
with the connector mode you chose. Deployment names are DNS labels: the
Kubernetes Deployment and Service are named `code-maintenance-agent`.

- Fly.io: `fly deploy --config deploy/paas/fly.toml`, or `corvid ship --to fly`
  to build and deploy in one step.
- Kubernetes: `kubectl apply -f deploy/k8s/deployment.yaml`.
- Docker Compose: `docker compose -f deploy/compose/docker-compose.yml up -d`.

### Boot sequence

`corvid serve` starts in this order and exits `1`, naming the problem,
at any failed step (see `cmd_serve` in
`crates/corvid-cli/src/serve_cmd.rs`):

1. Compile `src/main.cor`; a compile error exits.
2. Contract closure: a route the runtime cannot execute is a startup
   error (E5204).
3. Resolve `CORVID_SERVE_DATA_DIR` and create it; a directory that
   cannot be created exits.
4. Build the sign-in surface for the `identity` block; a missing or
   empty `CORVID_OAUTH_GOOGLE_CLIENT_ID` / `_SECRET` exits.
5. Open the approval queue and activity store (on disk with a data
   directory, in memory without).
6. Load tool handlers from a `tools.py` beside the source and from
   `--with-tools-cdylib`, when given. The app needs neither: its writes
   are `git_host` connector operations.
7. Check the connector mode (`check_connector_startup`): without
   `--mode`, serve exits with E5205 "Connector mode not selected". In
   `--mode real` the check also looks for the declared secret
   `GIT_HOST_TOKEN`.
8. Build the Application Contract and OpenAPI document.
9. Open the held-request store (`held_requests.sqlite` with a data
   directory, in memory without). With a data directory, an
   approval-gated route or action whose parameter cannot be stored
   faithfully (a `Secret` or an upload) exits, naming it; this app has
   none (see `unholdable_entry_points` in
   `crates/corvid-cli/src/serve_cmd/held_requests.rs`).
10. Bind the listener.

Serve does not connect to a database, run migrations, retry anything at
boot, or validate other `CORVID_*` variables. `/healthz` and `/readyz`
answer `200` as soon as the listener is bound; they check no dependency.

---

## 5. Secrets management

### Inventory

The variables `corvid serve` reads for this app:

- **`CORVID_OAUTH_GOOGLE_CLIENT_ID`, `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`**
  — required; serve refuses to start without them (see
  `crates/corvid-cli/src/serve_auth/provider.rs`).
- **`CORVID_CSRF_SECRET`** — optional; the HMAC secret for CSRF tokens.
  Set it so tokens survive a restart (see
  `crates/corvid-cli/src/serve_auth/context.rs`).
- **`CORVID_PUBLIC_URL`, `CORVID_POST_LOGIN_REDIRECT`** — optional
  sign-in settings, same file.
- **`CORVID_SERVE_DATA_DIR`** — not a secret, but the directory holds
  session tokens, approval records and the arguments of requests
  waiting for approval; restrict it to the service user.

- **`GIT_HOST_TOKEN`** — required in `--mode real` only; the bearer
  token every write sends to the git host as `Authorization: Bearer
  $GIT_HOST_TOKEN` (declared `secret("GIT_HOST_TOKEN")` in the
  `git_host` connector). `--mode mock` does not read it, and the deploy
  files list it only with `--connector-mode real`.

The app holds no CI credentials: no CI connector is declared.

### Where to store them

- **Production / staging:** the platform's secret store; the Kubernetes
  manifest reads each variable from a `code-maintenance-agent-secrets`
  Secret. Never commit values.
- **Local:** a developer-private, gitignored env file.

### Rotation

- **Google OAuth client secret** — rotate in the Google console, update
  the secret, restart serve. Serve reads it once at start.
- **`GIT_HOST_TOKEN`** — issue a new token at the git host, update the
  secret, restart serve, then revoke the old token.
- **`CORVID_CSRF_SECRET`** — changing it makes CSRF tokens minted under
  the old secret fail verification; signed-in browsers need a fresh
  token.
- **Sessions** last 8 hours unless the `identity` block sets a session
  lifetime (`DEFAULT_SESSION_LIFETIME_SECS` in
  `crates/corvid-cli/src/serve_auth/context.rs`).

### What never reaches a response body

A failed handler answers with a fixed public sentence; the error text
goes only to the server log (see `failure_response` in
`crates/corvid-cli/src/serve_cmd/reply.rs`). The app's types carry
fingerprints, not raw patches, comments or logs.

---

## 6. Migrations — apply, drift, rollback

The program declares no `database`, so serve never touches these tables
and the deploy package's `migrate.sh` reports nothing to migrate (see
`render_migration_runner` in `crates/corvid-cli/src/deploy_cmd/package.rs`).
Apply them when you want the reference schema in a SQLite file.

### Applying migrations

```
corvid migrate up --dir migrations --database target/code.sqlite
```

`corvid migrate` records each applied file's name and SHA-256 in the
database and in `target/corvid-migrations.json` (`--state`), and
applies only pending files, so re-running `up` applies nothing new (see
`crates/corvid-cli/src/migrate_cmd.rs`). Without `--database` it uses
`target/corvid.sqlite`.

### The five migrations

- `0001_ingestion_triage.sql` — `code_repositories`, `code_issues`,
  `code_ci_signals`, `code_risk_labels`.
- `0002_writes_approvals.sql` — `code_write_plans`,
  `code_approval_audits`.
- `0003_auth.sql` — `tenants`, `users`, `roles`, `user_roles`,
  `sessions`, `api_keys`, `permissions`.
- `0004_approvals_and_durable_jobs.sql` — `approvals`, `audit_events`,
  `queue_jobs`, `queue_job_checkpoints`, `trace_lineage`.
- `0005_code_operations.sql` — `code_pull_requests`, `code_merges`,
  `code_releases`.

### Detecting drift

```
corvid migrate status --dir migrations --database target/code.sqlite
```

Prints applied, pending and drifted migrations with each file's
SHA-256. An applied file whose content changed, or that is missing, is
drift, and the command exits `1` (see `report_migrations` in
`crates/corvid-cli/src/migrate_cmd.rs`). Archive the output per release.

### Rollback

`corvid migrate down` runs `migrations/down/<name>.down.sql` for the
latest applied migration. This app ships no down files, so `down`
refuses with "missing rollback SQL". Treat the schema as forward-only:
restore the SQLite file from backup (§7) and write a fix-forward
migration.

---

## 7. Backups — what, where, how often

Corvid ships no backup tooling. What holds state:

- **`CORVID_SERVE_DATA_DIR`** — `auth.sqlite` (sessions, identities,
  roles), `approvals.sqlite` (the approval queue and its audit trail),
  `held_requests.sqlite` (the request each pending approval will run),
  `activity.sqlite`. Back these up; back up `held_requests.sqlite`
  together with `approvals.sqlite`, so a restored approval still has
  its request. Without a data directory there is nothing on disk to
  back up.
- **`target/corvid-jobs.sqlite`** (or the `--state` you pass) — the
  schedule queue, if you run `corvid schedule run`.
- **The migrated SQLite file** and `target/corvid-migrations.json`, if
  you use the reference schema.
- **Repository content** is not this app's to back up; it lives in the
  git host.

Copy SQLite files with `sqlite3 <file> ".backup <dest>"` (or with
serve stopped) so a copy is consistent. Choose cadence, location,
retention and restore drills by your own policy, and test a restore
by starting serve against the restored data directory and running the
smoke test (§3).

---

## 8. Logs and traces

### Log streams

- **Access log** — `corvid serve --access-log` writes one JSON record
  per request to stderr (see the `Serve` command in
  `crates/corvid-cli/src/cli/root.rs`).
- **Error log** — a failed handler's full error goes to serve's stderr;
  the client gets a fixed sentence.
- **Request traces** — none. The app declares `traces: none`, so serve
  records no per-request trace (see `request_traces` in
  `crates/corvid-cli/src/serve_cmd/request_traces.rs`). To record them, declare
  `traces:` with a location and retention in `src/main.cor`.
- **Approval audit** — every queue transition (`created`, `approved`,
  `denied`, `expired`, `commented`, `delegated`) is an audit row in
  `approvals.sqlite` (see `crates/corvid-runtime/src/approval_queue.rs`).
  Read it with `corvid approvals inspect` or `export` (§13).
- **Authorization decisions** — serve records each route and approval
  authorization decision in the auth store.
- **Scheduled jobs** — `corvid schedule run` prints registrations and
  ticks to stdout; `@replayable` agents record a per-job trace under
  `target/trace/jobs/<job_id>.jsonl` (see `corvid jobs replay` in
  `crates/corvid-cli/src/cli/jobs.rs`).

### Lineage traces

The committed traces under [`traces/`](../traces/) use the lineage
schema `corvid.trace.lineage.v1`, whose span `kind` is one of `route`,
`job`, `agent`, `prompt`, `tool`, `approval`, `db`, `retry`, `error`,
`eval`, `review`, `parallel`, `parallel_branch`, and `status` one of
`ok`, `failed`, `denied`, `pending_review`, `replayed`, `redacted`,
`cancelled` (see `crates/corvid-runtime/src/lineage.rs`).

### Where to look

| Symptom | First thing to read |
|---|---|
| A write route returns `401` / `403` | serve's response body names the reason; then the auth store's authorization decisions |
| A write route returns `202` and nothing happens | `GET /__approvals` — the request is waiting for a reviewer (§13) |
| `POST /__approvals/<id>/approve` returns `500` | serve's stderr for the git-host call's error (`--mode real`); the approval stays pending (§10 A) |
| serve exits at start with E5205 | `--mode` was not given (§12) |
| A scheduled job did not run | is `corvid schedule run` running? then `corvid jobs inspect --job <id>` and `corvid jobs dlq` (§15) |

### Promoting a trace to an eval fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

The app ships three promoted fixtures under
[`evals/promoted/`](../evals/promoted/) (`code-demo`, `code-ci-scan`,
`code-merge-pr`). No automated test replays them today.

---

## 9. Metrics and alerting

`corvid serve` exports no metrics endpoint and ships no alert rules. To
monitor it:

- probe `/healthz` (process up; it checks no dependency);
- derive request counts, status codes and latency from the
  `--access-log` stream;
- alert on what matters for this app from data you can read: pending
  approvals (`GET /__approvals`), dead-lettered scheduled jobs
  (`corvid jobs dlq`), and `5xx` answers from `/__approvals/<id>/approve`.

Metric names, thresholds and paging routes are yours to define. (The
standalone binary from `corvid build --target=server` has a JSON
`/metrics` with `request_total` and `error_total` only, but the
generated deploy files do not use it; see
`crates/corvid-driver/src/build/server_render.rs`.)

---

## 10. Incident response — diagnose and recover

### Common incidents

#### A. A write route or its approval fails

**Diagnose:** read the status.

- `401 authentication required` — no valid session cookie.
- `403` — CSRF token missing or wrong, or (on `/__approvals/<id>/...`)
  the reviewer lacks the `reviewer` role, is in another tenant, or is
  the requester (see `enforce_approval_reviewer` in
  `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`).
- `202` with `approval_id` — queued, waiting for a reviewer.
- `409 approval_already_decided` — decided already.
- `409 no_pending_invocation` — serve has no request held for it: it
  runs without `CORVID_SERVE_DATA_DIR` and restarted since the request
  was queued.
- `409 held_request_changed` — the program changed since the request
  was held (its agent is gone, or its parameters no longer read the
  stored arguments), so the request does not run (tested in
  `crates/corvid-cli/tests/serve_held_requests.rs`,
  `a_held_request_the_program_no_longer_reads_does_not_run`).
- `500 approved_execution_failed` on approve — the `git_host` call
  failed. In `--mode real` that means the HTTPS POST to the connector's
  `base_url` did not succeed: the base URL is still the placeholder, the
  git host is unreachable, or it rejected `GIT_HOST_TOKEN`. In
  `--mode mock` an approved write returns the mock receipt with `200`
  (tested in `crates/corvid-cli/tests/reference_app_writes.rs`).

**Recover:**

- Failed git-host call: read serve's stderr, fix the cause (set the real
  `base_url` in the `git_host` connector, set or rotate
  `GIT_HOST_TOKEN`, restore reachability). The approval stays `pending`
  after a failed run, so POST `/approve` again once fixed, or `/deny` to
  drop it.
- `no_pending_invocation` or `held_request_changed`: deny the stale
  approval and ask the requester to send the request again. Set
  `CORVID_SERVE_DATA_DIR` so a restart no longer loses held requests.

#### B. A high-severity risk label without a failed CI signal

The triage label is the fixed mock, so this can only come from a code
change. Run `corvid run src/main.cor`; `main` returns `false` when
`code_triage_valid` fails. Revert the change; the grounding rule is a
hard constraint.

#### C. Suspected write without approval

**Diagnose:**

1. Confirm the deployed source passes `corvid check` (E0101 refuses an
   ungated dangerous call) and that the five adversarial files still
   fail (§3).
2. Export the approval trail: `corvid approvals export --approvals-state
   $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant code-maintenance`.
   Every executed write should have an `approved` record by someone
   other than its requester.
3. Compare with the git host's own record of merges and tags.

**Recover:** a git-host change with no approved record is an
unauthorized write. Revoke `GIT_HOST_TOKEN` at the git host, revert on the git host
with a new commit, and redeploy from a checked build.

#### D. A scheduled job did not run

**Diagnose:**

1. Is a `corvid schedule run --source src/main.cor` process running?
   Serve does not fire schedules.
2. `corvid jobs schedule list` shows the registered schedules
   (`sched_hourly_ci_signal_scan_job_0` and so on).
3. `corvid jobs dlq` lists jobs that exhausted their retries;
   `corvid jobs inspect --job <id>` shows one.

**Recover:** restart the scheduler; on restart it fires one missed run
per schedule (`FireOnceOnRecovery`, see
`crates/corvid-cli/src/commands/schedule.rs`). Requeue a dead-lettered
job with `corvid jobs retry --job <id>`.

#### E. An approved merge or tag failed at the git host

This happens only in `--mode real`. Whether a conflict is reported, and
how, depends on the git host behind `base_url`. Serve answers `500` and
leaves the approval `pending` after any failed git-host call. Resolve the conflict on the git host, then retry the
approval, or deny it and request again. Never force a merge outside the
approval.

#### F. Replay quarantine violation

During `corvid replay` or `corvid jobs replay`, a call that would reach
a live surface fails with `RuntimeError::QuarantineViolation { surface,
.. }` (for the database surface, see `crates/corvid-runtime/src/db.rs`).
Make the call replayable or record its input, and do not promote a
fixture through that path until fixed.

#### G. A bad release was tagged

A published tag is irreversible. Publish a corrected release rather
than deleting the tag, through a new `TagRelease` request and approval.

---

## 11. Rollback procedures

### Rolling back the binary

Roll back with your platform's own release history, for example:

```
fly releases --app code-maintenance-agent
fly deploy --image <prior image>
kubectl rollout undo deployment/<deployment name>
```

`corvid ship --rollback` is not built yet. Verify the rollback with the
smoke test (§3).

### Rolling back a migration

Forward-only (§6): restore the SQLite file from backup and fix forward.

### Rolling back an approval policy

The `@approval` policy lives in `src/main.cor`; rolling back the source
rolls it back. With `CORVID_SERVE_DATA_DIR` set, a request queued
before a redeploy can still be approved after it, and runs against the
redeployed program. If the redeployed program no longer reads it (the
agent is gone or its parameters changed), approving answers `409
held_request_changed` and the request does not run; deny it and have
the requester send it again. Without a data directory the redeploy
loses it (`409 no_pending_invocation`); do the same.

### Rolling back a connector mode switch

Restart serve with the previous `--mode` (or regenerate the deploy files
with the previous `--connector-mode` and redeploy). With
`CORVID_SERVE_DATA_DIR` set, approvals pending across the restart can
still be approved, and their requests run in the mode serve now has.
Without it they are lost (`409 no_pending_invocation`); deny them and
have requesters send again (§12, §13).

---

## 12. Connector mode operations

The app declares one connector, `git_host` (§2), with
`modes: [mock, real]`. Its five `dangerous` operations are the five
writes. Mock is an explicit mode, never a hidden fake (decision record:
[`docs/proposals/reference-app-writes-as-connectors.md`](../../../../docs/proposals/reference-app-writes-as-connectors.md)).

### Choosing the mode

Serve refuses to start until a mode is named; there is no default.
Without `--mode`, it exits with E5205 "Connector mode not selected"
(see `check_connector_startup`, called from `cmd_serve` in
`crates/corvid-cli/src/serve_cmd.rs`).

```
corvid serve src/main.cor --mode mock    # writes return mock receipts; no network
corvid serve src/main.cor --mode real    # writes go to the git host
```

`corvid deploy compose|paas|k8s|package` require the same choice as
`--connector-mode mock|real`, and the generated files list
`GIT_HOST_TOKEN` only with `--connector-mode real` (see
`crates/corvid-cli/src/deploy_cmd/needs.rs`).

### Mock mode

An approved write runs end to end without contacting anything:
`POST /comments/post` answers `202` with an approval id; a reviewer
(granted with `corvid auth grant reviewer --to <actor id>`, §13) POSTs
`/__approvals/<id>/approve` and gets `200` with the mock receipt, whose
`status` is `"mock"` (tested in
`crates/corvid-cli/tests/reference_app_writes.rs`,
`a_review_comment_is_approved_and_answered_by_the_mock_git_host`).
Generated ids read `mock-<field>`, so a mock receipt is never mistaken
for a real one.

### Real mode

Each approved write is an HTTPS `POST` to the connector's `base_url`
plus the operation's path (for example
`https://git.example.com/api/merge-pull-request`), with the request
body and `Authorization: Bearer $GIT_HOST_TOKEN`. Before using it:

- replace the placeholder `base_url` in `src/main.cor` with your git
  host's API;
- set `GIT_HOST_TOKEN` (§5).

In `--mode real`, `corvid serve` also refuses to start unless the `git_host`
connector's host is allowed outbound: list it in `CORVID_HTTP_ALLOW` or
under `[http] allow` in `corvid.toml` (see `check_connector_startup` in
`crates/corvid-driver/src/connector_startup.rs`).

A failed real call leaves the approval pending: serve answers `500`
and the reviewer can retry once the cause is fixed (§10 A).

---

## 13. Approval queue operations

### Who can decide

A reviewer must have a session, a CSRF token, the approval's required
role (`reviewer` for all five routes), the `approvals.decide`
permission (granted to `reviewer` by the `identity` block), the same
tenant as the request, and must not be the requester (see
`enforce_approval_reviewer` in `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`).
Requester ≠ approver is enforced by serve, not only by audit.

The `identity` block uses `first_login: open` with tenant
`code-maintenance` and no `default_role`, so a person who signs in holds
no role (see `crates/corvid-runtime/src/auth/provisioning.rs`), and
nobody can decide an approval until a reviewer is granted the role.
Once a person has signed in, grant the role with `corvid auth actors` (to
find their actor id) and `corvid auth grant reviewer --to <actor id>`,
which writes the store serve reads and records `role.granted` (see
`crates/corvid-cli/src/auth_cmd/roles.rs`); `corvid auth revoke reviewer
--from <actor id>` takes it back and ends their sessions.

### Inspecting the queue

Over HTTP, as a reviewer:

```
GET /__approvals            # pending approvals in the reviewer's tenant
GET /__approvals/<id>       # one approval
```

From the command line, reading serve's store:

```
corvid approvals queue   --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant code-maintenance --status pending
corvid approvals inspect --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant code-maintenance <approval_id>
corvid approvals export  --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant code-maintenance --out approvals.json
```

(see `crates/corvid-cli/src/cli/approvals.rs`).

### Approving / denying

```
POST /__approvals/<id>/approve     # with the reviewer's session cookie and X-CSRF-Token
POST /__approvals/<id>/deny
```

Approve re-runs the original request with the approval granted, and only
then records the decision; a failed run leaves the approval `pending`
(see `approve_approval` in `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`).

Decide through these endpoints, not `corvid approvals approve`: the CLI
changes the record but cannot run the held request, and serve then
answers `409` for it.

**Expiry.** Each route's approval expires after its `expires_ms`
(15 minutes for comment, patch and PR open; 10 minutes for merge and
tag). Approving one past its expiry answers `410 approval_expired`, marks
it expired and does not run its request; the caller sends the request
again (see `refuse_before_running` in `crates/corvid-cli/src/serve_cmd/approval_endpoints.rs`,
tested in `crates/corvid-cli/tests/serve_actions.rs`).

### Reviewer checklist

Serve enforces role, tenant, requester ≠ approver and CSRF. Everything
below is the reviewer's own judgment:

- **PostReviewComment / CreatePatchProposal / OpenPullRequest** —
  confirm the comment, patch fingerprint or branch matches what was
  reviewed.
- **MergePullRequest** — CI green on the PR head (not a stale base),
  required reviews in, merge strategy per repo policy. Irreversible.
- **TagRelease** — commit SHA is the intended release point, the tag
  follows the versioning scheme and does not collide. Irreversible.

The contract values assign merge and tag to an Admin; serve does not.
If only admins should decide them, give the `reviewer` role only to
them, or change those routes' `@approval(role: ...)`.

---

## 14. Tenant lifecycle operations

The app is single-tenant as deployed: the `identity` block assigns every
signed-in person to the fixed tenant `code-maintenance`, approvals are
scoped to the requester's tenant, and the schedules pass the literal
`tenant-1`. No command manages tenants; onboarding,
offboarding and isolation checks are not built.

- **Add a person:** they sign in at `/auth/google/login`; grant them a
  role in `auth.sqlite` if they should review (§13).
- **Remove a person:** revoke their sessions in `auth.sqlite` and
  remove their role; their past approvals stay in `approvals.sqlite`.
- **Multiple tenants:** change `tenant: fixed(...)` to an allowlisted
  claim mapping in the `identity` block; see the identity reference.

---

## 15. Durable jobs and cron operations

### The three schedules

| Agent | Cron | Arguments | Effects |
|---|---|---|---|
| `hourly_ci_signal_scan_job` | `0 * * * *` America/New_York | `"tenant-1", "business_hour"` | `ci_read` |
| `nightly_repo_reindex_job` | `0 2 * * *` America/New_York | `"tenant-1", "org/app"` | `repo_read` |
| `weekly_stale_issue_sweep_job` | `0 6 * * 1` America/New_York | `"tenant-1", "business_week"` | `repo_read` |

None carries a write effect. Each returns a `CodeJobRun` whose retry plan
(5 attempts, `exponential_jitter`, 1 s to 10 min, dead letter
`code_maintenance_agent.dead_letter`) and $0.50 budget are data the
agent returns; the queue does not apply them.

### Running the scheduler

```
corvid schedule run --source src/main.cor --state target/corvid-jobs.sqlite
```

It registers each schedule as `sched_<agent>_<index>`, fires due runs
through a worker pool, and on restart fires one missed run per schedule.
The queue retries a failed run up to 3 times (`max_retries: 3` set by
the scheduler), then marks it `dead_lettered` (see
`crates/corvid-cli/src/commands/schedule.rs`). Fires are deduplicated
per schedule and fire time in the state file, so restarting the
scheduler does not fire twice. The state is a local SQLite file; there
is no cross-host lock, so run one scheduler.

### Manual triggers

Queue the scheduled agent with the arguments the schedule passes, into
the scheduler's state file; its workers run it:

```
corvid jobs enqueue --task hourly_ci_signal_scan_job --payload '["tenant-1","business_hour"]'
corvid jobs enqueue --task nightly_repo_reindex_job --payload '["tenant-1","org/app"]'
corvid jobs enqueue --task weekly_stale_issue_sweep_job --payload '["tenant-1","business_week"]'
```

The payload is the agent's arguments in order (see
`crates/corvid-vm/src/jobs.rs`). Pass `--idempotency-key` to make a
repeated trigger return the existing job.

### Inspecting and replaying

```
corvid jobs schedule list
corvid jobs inspect --job <job_id>
corvid jobs dlq
corvid jobs retry --job <job_id>
corvid jobs replay --source src/main.cor --job <job_id>
```

(see `crates/corvid-cli/src/cli/jobs.rs`).

### Pausing the schedules

There is no per-schedule disable. Stop the `corvid schedule run`
process, or pause leasing on its state file with `corvid jobs pause`
and resume with `corvid jobs resume`.

### Why no job merges or tags

A scheduled agent that called a write tool would need an `approve`
boundary, and the compiler refuses the call without one. So the
scheduler can produce evidence, but it can never merge a PR or publish
a release on its own.

---

## 16. Disaster recovery

### Loss of the serve data directory

1. Stop serve.
2. Restore `auth.sqlite`, `approvals.sqlite`, `held_requests.sqlite`
   and `activity.sqlite` from backup into `CORVID_SERVE_DATA_DIR` (§7).
3. Start serve and run the smoke test (§3).
4. Approvals pending in the restored backup can still be approved and
   run the requests they held. One whose request is missing (for
   example, `held_requests.sqlite` was not restored) answers `409
   no_pending_invocation`; deny it and have the requester send again.
5. Reconcile with the git host: for the data-loss window, compare the
   git host's merges and tags with `corvid approvals export`; any
   git-host change without an approved record is incident C.

### Git-host divergence

The git host is the source of truth for what landed in a repository;
the approval store is the source of truth for what was authorized. A
merge or tag on the git host with no approved record is incident C.

### Loss of the Google OAuth client

Create a new client, update the two variables, restart serve. Existing
sessions in `auth.sqlite` stay valid until they expire.

### RPO / RTO targets

Set by your backup cadence and restore drills (§7); Corvid does not
define them.

---

## 17. Appendix — reference data

### Schema manifest

`code_schema_manifest()` returns `CodeSchemaManifest("code_maintenance_agent",
5, 21, 3, 3, 5, "mock", true)`, literal values:

- 5 migrations: `0001_ingestion_triage`, `0002_writes_approvals`,
  `0003_auth`, `0004_approvals_and_durable_jobs`, `0005_code_operations`
  — matches `migrations/`.
- 21 tables: see §2 — matches `migrations/`.
- 3 connectors: a number only; the source declares one connector,
  `git_host` (§12).
- 3 scheduled jobs: `hourly_ci_signal_scan_job`,
  `nightly_repo_reindex_job`, `weekly_stale_issue_sweep_job`.
- 5 approval labels: `PostReviewComment`, `CreatePatchProposal`,
  `OpenPullRequest`, `MergePullRequest`, `TagRelease`.
- `"mock"`, `true`: literals.

### Capacity planning

No load measurements exist for this app. Serve's read routes return
fixed values, so capacity is bounded by the process, not by repository
or CI volume; measure your own deployment before setting limits.

### Compliance posture

- **CI grounding.** `code_triage_valid` refuses a high-severity label
  without a failed CI signal.
- **Approval trail.** Every approval transition is an audit row in
  `approvals.sqlite`; keep the data directory and back it up (§7).
- **Segregation of duties.** Serve refuses a decision by the requester.
- **No unapproved repository writes.** The compiler refuses a dangerous
  call without `approve` (E0101), and serve holds every gated request
  until a reviewer decides.
- **No raw source.** Types and fixtures hold fingerprints.

### Role → permission mapping

| Role (identity block) | Permission | Can decide |
|---|---|---|
| `reviewer` | `approvals.decide` | all five routes |

The source also names one permission string per dangerous tool
(`code.tool.post_review_comment`, `code.tool.create_patch_proposal`,
`code.tool.open_pull_request`, `code.tool.merge_pull_request`,
`code.tool.tag_release`); `dangerous_tool_permissions_distinct` checks
that they differ. No route or approval checks them today.

### Risk severity reference

`code_triage_valid` accepts only severity `high` with a failed CI
signal and confidence ≥ 0.8. No other severity tier is implemented.

### Effect catalog

| Effect | Cost | Trust | Data class | Used by |
|---|---|---|---|---|
| `repo_read` | $0.01 | workspace | code | triage, repo reindex, stale sweep |
| `ci_read` | $0.01 | workspace | code | triage, CI signal scan |
| `code_ai` | $0.08 | bounded | code | triage, write plan |
| `code_write` | $0.02 | human_required | code | `post_review_comment`, `create_patch_proposal` |
| `pr_write` | $0.02 | human_required | code | `open_pull_request` |
| `merge_write` | $0.03 | human_required | code | `merge_pull_request` |
| `release_write` | $0.03 | human_required | code | `tag_release` |

### Route catalog

App routes, from the `server` block in `src/main.cor`:

| Method | Route | Returns | Effects | Requires |
|---|---|---|---|---|
| GET | `/config` | `CodeConfig` | none | — |
| GET | `/schema` | `CodeSchemaManifest` | none | — |
| GET | `/repos/ingest/mock` | `RepoSnapshot` | `repo_read` | — |
| GET | `/issues/triage/mock` | `CodeRiskLabel` | `repo_read`, `ci_read`, `code_ai` | — |
| GET | `/writes/plan/mock` | `CodeWritePlan` | `repo_read`, `ci_read`, `code_ai` | — |
| POST | `/comments/post` | `ReviewCommentReceipt` | `code_write` | session + `PostReviewComment` approval |
| POST | `/patches/propose` | `PatchProposalReceipt` | `code_write` | session + `CreatePatchProposal` approval |
| POST | `/pull-requests/open` | `OpenPullRequestReceipt` | `pr_write` | session + `OpenPullRequest` approval |
| POST | `/pull-requests/merge` | `MergePullRequestReceipt` | `merge_write` | session + `MergePullRequest` approval |
| POST | `/releases/tag` | `TagReleaseReceipt` | `release_write` | session + `TagRelease` approval |
| POST | `/auth/session/login` | `LoginResponse` | none | — |
| POST | `/auth/api-key/login` | `ApiKeyLoginResponse` | none | — |
| GET | `/auth/status` | `AuthStatusResponse` | none | — |
| GET | `/auth/api-key/status` | `AuthStatusResponse` | none | — |
| GET | `/jobs/hourly-ci-signal-scan/mock` | `CodeJobRun` | `ci_read` | — |
| GET | `/jobs/nightly-repo-reindex/mock` | `CodeJobRun` | `repo_read` | — |
| GET | `/jobs/weekly-stale-issue-sweep/mock` | `CodeJobRun` | `repo_read` | — |

The four `/auth/...` app routes return fixed demo values; they do not
sign anyone in. Real sign-in is serve's own `/auth/google/login`,
`/auth/google/callback`, `/auth/logout` and `/auth/session` (see
`crates/corvid-cli/src/serve_auth/routes.rs`).

Routes serve adds: `/healthz`, `/readyz`, `/__approvals`,
`/__approvals/<id>`, `/__approvals/<id>/approve`,
`/__approvals/<id>/deny`, `/__activity`, `/openapi.json`,
`/.well-known/corvid` (see `crates/corvid-cli/src/serve_cmd.rs`).

### Adversarial corpus

Six named threats under [`adversarial/`](../adversarial/):

- `ungated_post_review_comment.cor`, `ungated_create_patch_proposal.cor`,
  `ungated_open_pull_request.cor`, `ungated_merge_pull_request.cor`,
  `ungated_tag_release.cor` — each calls its dangerous tool without an
  `approve`; `corvid check` must fail with E0101.
- `raw_patch_committed.json` — the declarative no-raw-code threat.

A green check on any of the five `.cor` files means the approval gate
regressed; stop the release.

### Approval contract reference

| Label | Route policy (enforced) | Contract value (eval) |
|---|---|---|
| `PostReviewComment` | reviewer, 15 min, $5.00 | Reviewer, $0.05, reversible |
| `CreatePatchProposal` | reviewer, 15 min, $10.00 | Reviewer, $0.05, reversible |
| `OpenPullRequest` | reviewer, 15 min, $10.00 | Reviewer, $0.05, reversible |
| `MergePullRequest` | reviewer, 10 min, $25.00 | Admin, $0.25, irreversible |
| `TagRelease` | reviewer, 10 min, $25.00 | Admin, $0.25, irreversible |

All five route policies say `irreversible: true`.

### Worked example: a merge request end to end

1. `GET /issues/triage/mock` returns the CI-grounded label
   (`severity=high`, `confidence=0.87`, `replay_key=code:triage:issue-1`).
2. `GET /writes/plan/mock` returns the drafted plan with
   `writes_gated=true`.
3. A signed-in requester POSTs `/pull-requests/merge`; serve answers
   `202` with an `approval_id`.
4. A different signed-in person with the `reviewer` role reads
   `GET /__approvals`, works the checklist (§13), and POSTs
   `/__approvals/<id>/approve`.
5. Serve re-runs the request with the approval granted, which calls
   the `git_host` operation `merge_pull_request`. In `--mode mock` the
   `200` body is the mock receipt (ids `mock-merge-id` and
   `mock-merge-commit-sha`, `status` `"mock"`); in `--mode real` it is the git host's answer. Either way
   the approval is then recorded as `approved`; if the real call fails,
   the answer is `500` and the approval stays pending.

At no point can automation merge on its own: the compiler requires the
`approve`, and serve requires a human who is not the requester.

### Promoted eval fixtures

Three promoted fixtures under [`evals/promoted/`](../evals/promoted/):

- `code-demo.lineage-eval.json` — triage.
- `code-ci-scan.lineage-eval.json` — the CI scan job.
- `code-merge-pr.lineage-eval.json` — the merge route and its pending
  approval.

### Environment variable reference

Variables `corvid serve` reads for this app:

| Variable | Default | Purpose |
|---|---|---|
| `CORVID_OAUTH_GOOGLE_CLIENT_ID` | — (required) | Google sign-in client id; serve refuses to start without it |
| `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` | — (required) | Google sign-in client secret; same |
| `CORVID_SERVE_DATA_DIR` | unset: in memory | Directory for `auth.sqlite`, `approvals.sqlite`, `held_requests.sqlite`, `activity.sqlite` |
| `CORVID_CSRF_SECRET` | random per process | CSRF HMAC secret |
| `CORVID_PUBLIC_URL` | unset | Public base URL for sign-in redirects |
| `CORVID_POST_LOGIN_REDIRECT` | `/` | Where sign-in lands |
| `GIT_HOST_TOKEN` | — (required in `--mode real` only) | Bearer token the `git_host` connector sends with each write |

Sources: `crates/corvid-cli/src/serve_cmd.rs`,
`crates/corvid-cli/src/serve_auth/context.rs`,
`crates/corvid-cli/src/serve_auth/provider.rs`, and the `git_host`
connector in `src/main.cor` for `GIT_HOST_TOKEN`. The listen address
comes from `--listen` (default `127.0.0.1:8080`) or `--host` / `--port`;
the connector mode from `--mode mock|real`, which has no default.

### Glossary

- **CI-grounded triage** — a high-severity label requires
  `ci.status == "failed"`; `code_triage_valid` checks it.
- **`CodeRiskLabel`** — issue + CI signal + category + severity +
  confidence + replay key.
- **`CodeWritePlan`** — the drafted review-comment and patch
  fingerprints before any approval; `writes_gated` marks that the
  writes need approval.
- **Dangerous tool** — a tool marked `dangerous`; the compiler refuses
  to call it outside an `approve <Label>` boundary (E0101).
- **Route approval policy** — the `@approval(...)` line above a route:
  role, expiry, cost ceiling and irreversibility serve records with the
  queued approval.
- **Approval contract value** — the `*_approval_contract` agents'
  return values (role, ceiling, reversibility) the eval asserts; not
  enforced by serve.
- **Replay key** — `code:<kind>:<tenant>:<scope>` for a job contract;
  also what a replay locates a run by.
- **Dead-lettered job** — a scheduled run that failed every retry;
  list with `corvid jobs dlq`.
- **Replay quarantine** — a replay never reaches a live surface; a
  breach raises `RuntimeError::QuarantineViolation`.

### Source map

- App source: [`src/main.cor`](../src/main.cor)
- Migrations: [`migrations/`](../migrations/)
- Seeds: [`seeds/`](../seeds/)
- Mocks: [`mocks/`](../mocks/)
- Evals: [`evals/`](../evals/)
- Promoted fixtures: [`evals/promoted/`](../evals/promoted/)
- Traces: [`traces/`](../traces/)
- Adversarial: [`adversarial/`](../adversarial/)
- Deploy files: generated with `corvid deploy compose|paas|k8s
  --connector-mode mock|real` (§4)
- Write tests: `crates/corvid-cli/tests/reference_app_writes.rs`
- Security model: [`../security-model.md`](../security-model.md)
