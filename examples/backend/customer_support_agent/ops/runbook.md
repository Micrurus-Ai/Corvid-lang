# Customer Support Agent — Operator Runbook

This runbook is the operational source of truth for running the Customer
Support Agent backend in development, staging, and production. The
Support agent is a reference Corvid application: it triages support
tickets, drafts policy-grounded replies, tracks SLA deadlines, and
holds five support operations (reply send, refund, escalation, ticket
close, account credit) behind typed approval boundaries a human must
pass.

**The defining constraint: every customer-facing reply is
policy-grounded.** A draft reply carries a `PolicyCitation` with a
`provenance_id`, and the draft contract (`support_triage_contract_valid`
in [`src/main.cor`](../src/main.cor)) fails if the citation is missing.
The agent answers from policy, and a human approves the send.

**Read this first: what the reference app is, and what it is not.** The
app's read routes return fixed demo values (one ticket, one citation,
one SLA job); it reads no database and calls no model. Its five writes
are `dangerous` operations of one connector declared in source,
`helpdesk` (§2, §12): in `--mode mock` an approved write answers a mock
receipt, and in `--mode real` it is a real HTTPS call to a placeholder
helpdesk URL the integrator replaces. The migrations, seeds and mocks
describe the schema the app is designed against, and the evals and
adversarial fixtures prove its compile-time guarantees. Every procedure below says which part is the Corvid runtime
(and cites the code that does it) and which part an operator supplies.

The schema manifest at [`src/main.cor`](../src/main.cor)
(`support_schema_manifest`) declares the counts the app is designed for
(5 migrations / 20 tables / 3 connectors / 3 durable jobs / 5 approval
contracts / policy-grounded). The migrations, tables, jobs and approval
contracts exist in the app folder; the three connectors counted there
are the designed read connectors, named in the design but not declared
in source (§2). The one connector the source does declare, `helpdesk`
for the writes, is not part of that count.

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

### What the Customer Support Agent does

The source declares three cron schedules and a typed HTTP surface for the
work a support team's assistant performs:

- `sla_breach_scan_job` (cron `0 * * * *` America/New_York, hourly) — the
  SLA scan. SLA work is time-sensitive, so it is declared hourly rather
  than nightly. It flags; it does not reply, escalate, or close.
- `nightly_csat_rollup_job` (cron `0 2 * * *` America/New_York) — the
  customer-satisfaction rollup. Observational.
- `policy_reindex_job` (cron `0 3 * * *` America/New_York) — the policy
  corpus refresh that keeps `PolicyCitation` provenance current.

In the reference app each job agent returns a typed `SupportJobRun`
description (contract, retry plan, idempotency and replay keys) rather
than scanning real tickets; the real scan, rollup and reindex logic is
the integrator's to write. `corvid serve` does not run these schedules;
`corvid schedule run` does (§15).

Every support write passes one of five `approve` boundaries. The
developer declared two things per write, and they are not the same
(see §13 for what an operator must know):

- the **contract data** each `*_approval_contract` agent returns, which
  the eval suite checks (role gradient, ceiling, reversibility);
- the **route `@approval` policy**, which `corvid serve` enforces when a
  person calls the route.

| Approval label | Tool | Effect | Contract role / ceiling / reversible (eval-checked) | Route `@approval` serve enforces (role, expiry, ceiling) |
|---|---|---|---|---|
| `SendSupportReply` | `send_support_reply` | `support_write` | Reviewer / $0.05 / no | `reviewer`, 15 min, $5 |
| `IssueSupportRefund` | `issue_support_refund` | `refund_write` | Admin / $0.25 / no | `reviewer`, 10 min, $1000 |
| `EscalateTicket` | `escalate_ticket` | `escalate_write` | Reviewer / $0.05 / yes | `reviewer`, 15 min, $10 |
| `CloseTicket` | `close_ticket` | `ticket_write` | Reviewer / $0.05 / yes | `reviewer`, 15 min, $10 |
| `ApplyAccountCredit` | `apply_account_credit` | `credit_write` | Admin / $0.25 / no | `reviewer`, 10 min, $1000 |

The contract data encodes the intended blast radius: the two Admin
contracts move money (refund, goodwill credit). The served routes do not
yet enforce it: every route's `@approval` names the `reviewer` role, so
any reviewer can approve a refund or a credit. Treat the Admin column as
the policy your reviewers follow by hand until the route policies are
aligned with the contracts.

### What the Customer Support Agent does NOT do

- **It does not reply without policy grounding.** Every `SupportDraftReply`
  carries a `PolicyCitation`; the draft contract fails without it.
- **It does not send a reply, issue a refund, escalate, close, or credit
  without human approval.** Every one of those operations is `dangerous` and
  the compiler rejects a call without a prior `approve <Label>(...)`
  (`E0101`, see [docs/reference/errors.md](../../../../docs/reference/errors.md);
  proved by the five fixtures in [`adversarial/`](../adversarial/)).
  Drafting a reply is allowed; *sending* it without approval does not
  compile.
- **It does not talk to a real provider unless you say so.** The read
  routes return fixed demo values, so `corvid eval` and `corvid replay`
  stay reproducible. The writes go through the `helpdesk` connector, and
  `corvid serve` refuses to start until the operator names its mode:
  `mock` answers a mock receipt, `real` calls the helpdesk (§12).
- **It does not store raw customer PII in its schema.** The migrations
  hold fingerprints (`customer_fingerprint`, `subject_fingerprint`,
  `body_fingerprint`) and provenance ids, not raw ticket bodies.
- **It does not auto-resolve or auto-refund.** The three scheduled agents
  use only `ticket_read` or `policy_search`; none of them can call a
  write operation.

### Service-level objectives

These are targets the operator sets and measures; Corvid does not
measure them for you (§9).

- Availability: 99.9 % monthly for `GET /tickets/triage/mock` and
  `GET /replies/draft/mock`; 99.5 % for the five `POST` write routes
  (lower because approval-gated).
- Latency (p99): the triage and draft routes under 1200 ms and 1500 ms.
- Grounding integrity: 100 % of drafted replies carry a policy citation.
  Any ungrounded reply is a Sev-2.
- SLA integrity: the hourly SLA scan fires every hour; a missed scan that
  lets a ticket breach undetected is a Sev-3.

---

## 2. Architecture map

### Process layout

Two Corvid processes run the app. Both are the `corvid` binary; neither
is a separately built server binary.

```
+-----------------------------------+
| corvid schedule run               |  <-- the three `schedule`
|   --source src/main.cor           |      declarations; durable queue
|   (queue: target/corvid-jobs.sqlite)     + worker pool
+-----------------------------------+
+-----------------------------------+
| corvid serve src/main.cor         |  <-- HTTP routes, Google sign-in,
|   --mode mock|real                |      approval queue, /healthz,
|   (state: $CORVID_SERVE_DATA_DIR) |      /readyz, /openapi.json,
|                                   |      helpdesk writes
+-----------------------------------+
```

- `corvid serve` compiles `src/main.cor` and serves every declared route,
  the sign-in routes for the `identity` block, the approval endpoints
  (`/__approvals`), `/healthz`, `/readyz`, `/.well-known/corvid` and
  `/openapi.json` (see crates/corvid-cli/src/serve_cmd.rs).
- `corvid schedule run --source src/main.cor` registers the three
  `schedule` declarations in a durable SQLite queue and fires them
  through a worker pool (see crates/corvid-cli/src/commands/schedule.rs).

There is no OTLP exporter, `/metrics` endpoint or policy index in this
process layout (§8, §9).

### Data classes

The effects declare three data classes:

- `customer` — `ticket_read`, `support_ai`, `support_write`,
  `escalate_write`, `ticket_write`.
- `internal` — `policy_search`.
- `financial` — `refund_write`, `credit_write`.

### Storage surfaces

- **Runtime state `corvid serve` keeps** (see
  crates/corvid-cli/src/serve_cmd.rs and
  crates/corvid-cli/src/serve_auth/context.rs). With
  `CORVID_SERVE_DATA_DIR` set, these live as SQLite files in that
  directory; without it they are in memory and lost on restart:
  - `approvals.sqlite` — the approval queue (`approval_queue`) and its
    audit trail (`approval_queue_audit`).
  - `auth.sqlite` — signed-in actors, sessions, role grants
    (`auth_actor_roles`) and authorization decisions
    (`auth_audit_events`).
  - `held_requests.sqlite` — each request waiting for its approval
    (agent and arguments), so an approval decided after a restart still
    runs it (crates/corvid-cli/src/serve_cmd/held_requests.rs).
  - `activity.sqlite` — each signed-in person's action history.
- **Runtime state `corvid schedule run` keeps**: the durable queue file
  given by `--state` (default `target/corvid-jobs.sqlite`), holding
  schedules, jobs, attempts and checkpoints.
- **The app's designed schema** (5 migrations, 20 tables) in
  [`migrations/`](../migrations/). `corvid migrate up` applies it (§6),
  but no route in the reference app reads or writes these tables:
  - Support domain (`0001`/`0002`/`0005`, 8 tables): `support_tickets`,
    `support_policy_citations`, `support_draft_replies`,
    `support_sla_jobs`, `support_approval_audits`, `support_escalations`,
    `support_ticket_closures`, `support_account_credits`.
  - Auth (`0003`, 7 tables): `tenants`, `users`, `roles`, `user_roles`,
    `sessions`, `api_keys`, `permissions`.
  - Approvals + jobs + lineage (`0004`, 5 tables): `approvals`,
    `audit_events`, `queue_jobs`, `queue_job_checkpoints`,
    `trace_lineage`.

  The runtime's own approval, session and job records live in the files
  above, not in these tables.

### Connector layout

The design names three connectors — `tickets_connector` (`ticket_read`),
`policy_connector` (`policy_search`) and `support_ai_connector`
(`support_ai`) — and the schema manifest counts them. None is declared
in `src/main.cor` yet: the effects exist, and the agents that use them
return fixed values.

One connector is declared: `helpdesk`, which carries the five writes
(see the `connector helpdesk` block in [`src/main.cor`](../src/main.cor)):

| Operation | Effect | Real call | Mock receipt |
|---|---|---|---|
| `send_support_reply` | `support_write` | `POST /replies` | `status` `"mock"` |
| `issue_support_refund` | `refund_write` | `POST /refunds` | `status` `"mock"` |
| `escalate_ticket` | `escalate_write` | `POST /escalations` | id `"mock-escalation"`, `status` `"mock"` |
| `close_ticket` | `ticket_write` | `POST /closures` | id `"mock-closure"`, `status` `"mock"` |
| `apply_account_credit` | `credit_write` | `POST /credits` | id `"mock-credit"`, `status` `"mock"` |

The block declares `base_url: "https://helpdesk.example.com/api"` (a
placeholder the integrator replaces), `auth:
bearer(secret("HELPDESK_TOKEN"))`, `timeout: 10s`, `redirects: never`,
`published: no` and `modes: [mock, real]`. Each operation is `dangerous`,
so it runs only after its `approve` boundary (§13).

### The triage → draft → approve → send pipeline

The core customer-facing flow is four stages, and the grounding +
approval guarantees live at specific points in it:

1. **Triage** (`GET /tickets/triage/mock`, effects `ticket_read`,
   `policy_search`, `support_ai`). Returns the demo ticket classified
   with a confidence and a `PolicyCitation` — grounding starts here.
2. **Draft** (`GET /replies/draft/mock`, same effects). Returns a
   `SupportDraftReply` that inherits the triage's citation. The draft
   contract (`support_triage_contract_valid`) fails if the reply is not
   grounded, its citation has no provenance, or its approval label is
   wrong.
3. **Approve** (`POST /__approvals/<id>/approve`). A signed-in person with
   the `reviewer` role checks the request and approves it. This is the
   point where a human takes responsibility for the customer-facing
   message.
4. **Send** (`POST /replies/send`, effect `support_write`, gated by
   `approve SendSupportReply`). The first call answers `202` with an
   approval id; the send runs only when a reviewer approves. The compiler
   guarantees `send_support_reply` cannot be called without the `approve`
   boundary.

**Grounding is enforced at stage 2 (draft, in the contract the eval
checks), human responsibility at stage 3 (approve), and the compiler
gate at stage 4 (send).** The refund, escalate, close, and credit flows
skip stages 1–2 but share stages 3–4.

---

## 3. Setup — local development

### Prerequisites

- Corvid toolchain installed. `corvid --version` prints
  `<version> (<commit>, <date>)`, for example `0.0.1 (e8efa23,
  2026-06-04)` (see crates/corvid-cli/src/cli/root.rs).
- `sqlite3`, only if you want to load the designed schema and seed data.
- A writable `target/` directory.

### First-time local boot

```
# from the repo root
cd examples/backend/customer_support_agent
corvid check src/main.cor
export CORVID_OAUTH_GOOGLE_CLIENT_ID=local-placeholder
export CORVID_OAUTH_GOOGLE_CLIENT_SECRET=local-placeholder
corvid serve src/main.cor --mode mock --listen 127.0.0.1:8088
```

- The app declares the `helpdesk` connector, so `corvid serve` refuses
  to start without `--mode mock` or `--mode real` (`E5205 Connector mode
  not selected`); there is no default. Use `mock` locally: an approved
  write answers a mock receipt and calls nothing (tested in
  crates/corvid-cli/tests/reference_app_writes.rs).
- The `identity support_users` block declares Google sign-in, so
  `corvid serve` refuses to start until both
  `CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`
  are set and non-blank (see crates/corvid-cli/src/serve_auth/provider.rs;
  tested in crates/corvid-cli/tests/serve_smoke.rs, which starts this app
  with placeholder values). Placeholders are enough to serve the `GET`
  routes; signing in needs a real Google OAuth client.
- Without `CORVID_SERVE_DATA_DIR`, approvals, the requests they hold and
  sessions live in memory; the startup banner says so.
- `--listen` defaults to `127.0.0.1:8080`; `--host` and `--port` override
  its halves.

The startup banner lists every route, marks the five write routes
`(approval-gated -> 202 + queued)`, and lists the `/__approvals` and
`/auth/...` endpoints (see crates/corvid-cli/src/serve_cmd.rs).
`GET /config` returns `SupportConfig("customer_support_agent", "mock",
true)` — `connector_mode` there is a literal in the source, not the
mode `corvid serve` was started with.

The designed schema and demo rows are separate from `corvid serve`. To
inspect them, apply them to a scratch database (§6):

```
corvid migrate up --dir migrations --database target/support.sqlite
sqlite3 target/support.sqlite < seeds/demo.sql
```

### Smoke test the local boot

In a second shell:

```
curl -s http://127.0.0.1:8088/healthz -o /dev/null -w '%{http_code}\n'   # 200
curl -s http://127.0.0.1:8088/schema | jq
curl -s http://127.0.0.1:8088/tickets/triage/mock | jq '.grounded, .confidence'
curl -s http://127.0.0.1:8088/replies/draft/mock | jq '.grounded, .approval_label'
curl -s http://127.0.0.1:8088/sla/jobs/mock | jq '.replay_key'
curl -s http://127.0.0.1:8088/jobs/sla-breach-scan/mock | jq '.contract.job_kind'
curl -s http://127.0.0.1:8088/eval/dashboard/mock | jq '.approval_gated_writes'
```

Expected: `grounded` is `true`, `confidence` is `0.9`, `approval_label` is
`SendSupportReply`, `replay_key` is `support:sla:ticket-1`, `job_kind` is
`sla_breach_scan`, `approval_gated_writes` is `5`. `GET /schema` is
checked for every reference app in
crates/corvid-cli/tests/serve_smoke.rs. If `grounded` is ever `false` or a
draft lacks a citation, *do not deploy* — the policy-grounding invariant
has regressed.

### Run the typed eval suite

```
corvid eval evals/support_ops_eval.cor
```

Must exit 0 (tested in crates/corvid-cli/tests/reference_apps.rs). The
report prints `values: 11/11 passed`: one eval with eleven assertions
covering the maturity-bar minima, the five approval contracts, the
role/reversibility gradient, cost ceilings, the three cron schedules, job
bounding, replay keys, the mock default, label uniqueness, and the
policy-grounded reply. The JSON and HTML reports land under
`evals/target/eval/support_ops_eval/`.

### Confirm the adversarial gates

```
corvid check adversarial/ungated_send_support_reply.cor      # → E0101
corvid check adversarial/ungated_issue_support_refund.cor    # → E0101
corvid check adversarial/ungated_escalate_ticket.cor         # → E0101
corvid check adversarial/ungated_close_ticket.cor            # → E0101
corvid check adversarial/ungated_apply_account_credit.cor    # → E0101
```

Each must fail with `E0101` (a `dangerous` tool called without a matching
prior `approve`); CI checks it (`every_adversarial_program_is_refused_with_the_code_it_promises` in `crates/corvid-cli/tests/reference_apps.rs`). The declarative `adversarial/ungrounded_reply.json` is
the sixth named threat (no ungrounded reply); no command runs it — it
states the rule the draft contract and eval case 11 enforce.

### Promote a new fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

The promotion writes `<trace_id>.lineage-eval.json`, a
`corvid.eval.lineage_fixture.v1` record (see
crates/corvid-cli/src/eval_cmd/promote.rs and
crates/corvid-runtime/src/lineage_eval.rs), checked into git so the next
release replays it deterministically.

---

## 4. Setup — staging and production deployment

### Topology

- **Edge** — TLS termination, rate limit, request id injection. Corvid
  does not bundle an edge proxy; use `nginx`, `envoy`, or the cloud
  provider's L7 load balancer.
- **App** — **one** `corvid serve` replica. Do not run several behind a
  load balancer yet: sessions, approvals and the requests they hold are
  SQLite files in one host's `CORVID_SERVE_DATA_DIR`, and a replica on
  another host does not see them. On the same host, an approval decided
  after a restart or deploy still runs the request it held (tested in
  crates/corvid-cli/tests/serve_held_requests.rs,
  `an_approval_decided_after_a_restart_runs_the_request_it_held`).
- **Scheduler** — one `corvid schedule run` process per queue state file
  (§15).

### Deployment files

The deployment files come from the program, so they always match what it
reads. Generate them where you deploy from:

```
corvid deploy compose examples/backend/customer_support_agent --connector-mode real --out deploy/compose   # Dockerfile, docker-compose.yml, .env.example
corvid deploy paas examples/backend/customer_support_agent --connector-mode real --out deploy/paas         # Dockerfile, fly.toml, render.yaml, secrets.example
corvid deploy k8s examples/backend/customer_support_agent --connector-mode real --out deploy/k8s           # deployment.yaml
```

The app declares the `helpdesk` connector, so `--connector-mode mock` or
`--connector-mode real` is required: the generator refuses to write
files without it and never picks one (see
crates/corvid-cli/src/deploy_cmd/needs.rs; tested in
crates/corvid-cli/tests/deploy_manifests.rs). The same holds for
`corvid deploy package`. Choose `mock` for a staging deploy that must not
reach the helpdesk, and `real` only when the agent may send replies and
move money (§12).

Each file names every variable the program reads at start — for this app
`CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`,
plus `HELPDESK_TOKEN` when the mode is `real` (see
crates/corvid-cli/src/deploy_cmd/needs.rs and
crates/corvid-driver/src/program_requirements.rs). The image runs
`corvid serve /app/src/main.cor` with the chosen mode and health-checks
`/healthz` and `/readyz` (see crates/corvid-cli/src/deploy_cmd/mod.rs).

Add yourself what the generator does not set:

- `CORVID_SERVE_DATA_DIR` on a volume that outlives a deploy, so
  approvals, the requests they hold and sessions survive a restart.
- `CORVID_CSRF_SECRET`, so CSRF tokens survive a restart.
- `CORVID_PUBLIC_URL`, the external origin, so the Google callback URL is
  `https://<origin>/auth/google/callback` rather than one built from the
  request's `Host` (see crates/corvid-cli/src/serve_auth/routes.rs).
- The `corvid schedule run` process, which the generated files do not
  start.

The generated names are the app folder's name written as a DNS label,
`customer-support-agent`, which Kubernetes and Fly.io accept (see
`app_name_of` in `crates/corvid-cli/src/deploy_cmd/mod.rs`).

- Fly.io: `fly deploy --config deploy/paas/fly.toml`, or `corvid ship --to
  fly` to build and deploy in one step.
- Kubernetes: `kubectl apply -f deploy/k8s/deployment.yaml` (it reads the
  secrets from a Secret named `<app>-secrets`).
- Docker Compose: `docker compose -f deploy/compose/docker-compose.yml up -d`.

### Boot sequence

What `corvid serve` does at start, in order (see
crates/corvid-cli/src/serve_cmd.rs, `cmd_serve`):

1. Compile `src/main.cor`. A compile error prints the diagnostics and
   exits `1`.
2. Check contract closure: every route the contract advertises must be
   executable by this runtime, or it exits `1` naming each route.
3. Resolve `CORVID_SERVE_DATA_DIR` if set (creating it); a directory that
   cannot be created exits `1`.
4. Resolve the `identity` block: missing or blank Google client variables
   exit `1` naming them.
5. Open the approval queue and activity store (on disk under the data
   directory, otherwise in memory).
6. Check the connector mode: without `--mode mock` or `--mode real` it
   refuses to start with `E5205 Connector mode not selected` (tested in
   crates/corvid-cli/tests/reference_app_writes.rs).
7. Build the Application Contract and OpenAPI document served at
   `/.well-known/corvid` and `/openapi.json`.
8. Open the held-request store (`held_requests.sqlite` under the data
   directory, otherwise in memory). With a data directory, an
   approval-gated route or action whose parameter cannot be stored
   faithfully (a `Secret` or an upload) exits `1` naming it; this app
   has none (see `unholdable_entry_points` in
   crates/corvid-cli/src/serve_cmd/held_requests.rs).
9. Bind the listener. A bind failure exits non-zero.

`corvid serve` does not connect to a database, run migrations, retry a
connection, start the scheduler, call the helpdesk, or check a policy
index at start; it reads no other `CORVID_*` variable for this app. Run migrations as a
separate step (§6) and the scheduler as a separate process (§15).
`/healthz` and `/readyz` answer `200` as soon as the listener is up; they
check nothing deeper.

On `SIGTERM` or Ctrl-C the server stops accepting connections and drains
active requests for up to 30 seconds.

---

## 5. Secrets management

### Inventory

What the running app reads:

- **`CORVID_OAUTH_GOOGLE_CLIENT_ID` / `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`**
  — the Google OAuth client for the `identity` block. Read at start;
  missing or blank refuses to start (see
  crates/corvid-cli/src/serve_auth/provider.rs).
- **`CORVID_CSRF_SECRET`** — the HMAC secret for CSRF double-submit
  tokens. Optional: without it each process generates a random 32-byte
  secret, so tokens stop working after a restart (see
  crates/corvid-cli/src/serve_auth/context.rs).
- **`HELPDESK_TOKEN`** — the bearer token the `helpdesk` connector sends
  as `Authorization: Bearer $HELPDESK_TOKEN` on every real write. It is a
  declared secret (`secret("HELPDESK_TOKEN")` in the `connector helpdesk`
  block), and must be set when the app runs with `--mode real`. In
  `--mode mock` nothing is sent.
- **The data directory** (`CORVID_SERVE_DATA_DIR`) — not a secret, but it
  holds sessions and the approval trail; restrict it to the server's
  user.

What the integrator adds when the design's read connectors are wired in:
the ticketing-provider credentials. Corvid reads a program's secrets by
the literal names its source passes to `secret("...")`, and `corvid
deploy` then lists them; today the source reads one, `HELPDESK_TOKEN`.

### Where to store them

- **Production:** a secret manager (Vault, AWS SM, GCP SM, a Kubernetes
  Secret). Never in env files committed to git.
- **Staging:** the same, in a separate secret namespace.
- **Local:** a developer-private `.env.local` (gitignored). Never check
  in real provider credentials.

### Rotation

- **Google OAuth client secret** — rotate in the Google console, update
  the secret, restart `corvid serve`. Existing sessions stay valid.
- **`CORVID_CSRF_SECRET`** — changing it invalidates outstanding CSRF
  tokens; signed-in pages fetch a fresh one.
- **`HELPDESK_TOKEN`** — in `real` mode it is sent with every write,
  refunds and credits included, so treat a suspected leak as a Sev-1 (it can move money): rotate
  it at the helpdesk, update the secret, restart `corvid serve`.

Corvid has no command that rotates these for you.

### What never gets logged

- `--access-log` writes only the method, matched route, status and
  elapsed time per request (see crates/corvid-cli/src/serve_cmd.rs,
  `log_request`).
- A failed approved execution answers with a public sentence, never the
  error's own text; the full detail goes to the server log.
- The app declares `traces: none`, so served requests are not recorded
  (§8).

---

## 6. Migrations — apply, drift, rollback

`corvid migrate` applies the SQL files in `migrations/` to a SQLite file
and records each applied file's SHA-256 in a state file (see
crates/corvid-cli/src/cli/migrate.rs and
crates/corvid-cli/src/migrate_cmd.rs; tested in
crates/corvid-cli/tests/migrate.rs). The app declares no `database`
block, so give the database with `--database`.

### Applying migrations

```
corvid migrate status --dir migrations --database target/support.sqlite
corvid migrate up     --dir migrations --database target/support.sqlite
```

`--database` defaults to `target/corvid.sqlite` and `--state` to
`target/corvid-migrations.json`. `up` applies pending files in order in
one transaction. Re-running is safe because applied files are tracked by
name and hash, not because the SQL checks anything: the files are plain
`CREATE TABLE` statements and would fail if run twice by hand. `--dry-run`
reports without applying.

### The five migrations

- `0001_support_triage.sql` — `support_tickets`, `support_policy_citations`,
  `support_draft_replies`.
- `0002_approvals_sla.sql` — `support_sla_jobs`, `support_approval_audits`.
- `0003_auth.sql` — `tenants`, `users`, `roles`, `user_roles`,
  `sessions`, `api_keys`, `permissions`.
- `0004_approvals_and_durable_jobs.sql` — `approvals`, `audit_events`,
  `queue_jobs`, `queue_job_checkpoints`, `trace_lineage`.
- `0005_support_operations.sql` — `support_escalations`,
  `support_ticket_closures`, `support_account_credits`.

All five apply cleanly in order with the seed data on top (tested in
crates/corvid-cli/tests/reference_apps.rs,
`customer_support_agent_triage_and_drafts_are_policy_grounded`).

### Detecting drift

```
corvid migrate status --details --dir migrations --database target/support.sqlite
```

Prints one sentence saying what is applied and what is pending. With
`--details` it then prints `applied_count`, `pending_count`,
`drift_count` and one line per migration with its hash. Drift — an
applied file whose content changed or that disappeared — prints one
`drift:` line each and exits `1`; `up` refuses to run while drift
exists. Archive the `status --details` output per release.

### Rollback

`corvid migrate down` rolls back the latest applied migration by running
`migrations/down/<name>.down.sql` (`--down-dir` to change it). This app
ships no down files, so `down` fails naming the missing file: support
migrations are **forward-only** in practice. To revert: restore the
database from a backup taken before the bad migration (§7), roll back the
release, write a fix-forward migration.

---

## 7. Backups — what, where, how often

Corvid ships no backup tooling; schedule and retention are the
operator's policy. What to back up:

- **`$CORVID_SERVE_DATA_DIR/approvals.sqlite`** — the approval queue and
  its audit trail: the record of every approved, denied and expired
  support write.
- **`$CORVID_SERVE_DATA_DIR/held_requests.sqlite`** — the request each
  pending approval will run. Back it up together with
  `approvals.sqlite`, so a restored approval still has its request.
- **`$CORVID_SERVE_DATA_DIR/auth.sqlite`** — actors, role grants,
  sessions, authorization decisions.
- **`$CORVID_SERVE_DATA_DIR/activity.sqlite`** — per-person action
  history.
- **The scheduler's queue file** (`--state`, default
  `target/corvid-jobs.sqlite`) — schedules, jobs and checkpoints.
- **The app's database** (once the integrator connects one) and the
  migration state file.

These are SQLite files: copy them with `sqlite3 <file> ".backup
<dest>"` or a filesystem snapshot, not a plain `cp` of a file in use.

A suggested policy to adapt: hourly snapshots of the data directory to
object storage in a separate account with an immutable retention lock,
retention matched to the customer-data and financial-records windows,
and a weekly restore drill that runs the smoke test (§3) against the
restored files.

---

## 8. Logs and traces

### Log streams

- **Startup banner** — stdout: the listen address, whether state is on
  disk or in memory, every route, and the admin endpoints.
- **Access log** — with `corvid serve --access-log`, one JSON line per
  request on stderr: `{"event":"http_request","method",...,"route",
  "status","elapsed_ms"}` (see crates/corvid-cli/src/serve_cmd.rs).
- **Errors** — stderr: start refusals, and the full detail of a failed
  approved execution.
- **Scheduler** — `corvid schedule run` prints each registered schedule,
  each tick that enqueued fires, and a final `result:` line.

### Request traces

The app declares `traces: none`, so `corvid serve` records no per-request
trace (see crates/corvid-cli/src/serve_cmd/request_traces.rs). To record
them, declare a `traces:` block with `location:` and `keep:`; each
request is then written under that location and its run id returned in
the `Corvid-Run` response header.

Scheduled jobs of `@replayable` agents record per-job traces under
`target/trace/jobs/<job_id>.jsonl`, which `corvid jobs replay` reads
(§15).

### Lineage records

The checked-in traces under [`traces/`](../traces/) use the
`corvid.trace.lineage.v1` schema. Each record carries:

- `kind` ∈ `{ route, job, agent, prompt, tool, approval, db, retry,
  error, eval, review, parallel, parallel_branch }` and `status` ∈ `{ ok,
  failed, denied, pending_review, replayed, redacted, cancelled }` (see
  crates/corvid-runtime/src/lineage.rs).
- `replay_key`, `effect_ids`, `approval_id`, `data_classes` and the
  redaction fields.

### Approval audit events

The approval trail lives in `approval_queue_audit` in
`$CORVID_SERVE_DATA_DIR/approvals.sqlite`. Its `event_kind` vocabulary
(see crates/corvid-runtime/src/approval_queue.rs):

| event_kind | When |
|---|---|
| `created` | a write was queued for approval |
| `approved` | a reviewer approved it and the held request ran |
| `denied` | a reviewer denied it |
| `expired` | it was expired after its deadline |
| `commented` | a comment was added (CLI) |
| `delegated` | it was delegated to another actor (CLI) |

Each row has `approval_id`, `tenant_id`, `actor_id`, `status_before`,
`status_after`, `reason`, `trace_id` and `created_ms`. Every approval
decision through `/__approvals` is also recorded as an authorization
decision in `auth_audit_events` in `auth.sqlite`. Corvid writes no
`reply.send`, `refund.issue` or similar event of its own; an executed
write is the `approved` row for its approval.

### Where to look

| Symptom | First thing to read |
|---|---|
| A `POST` write route returns 401 | the caller has no valid session cookie |
| An approve returns 403 | the response's `error` text (missing role, missing `approvals.decide`, cross-tenant, self-approval, or CSRF) |
| An approve returns 409 | `approval_already_decided`; `no_pending_invocation` (no held request: serve restarted without `CORVID_SERVE_DATA_DIR`, §13); or `held_request_changed` (the program no longer reads the held request, §13) |
| An approve returns 500 | `GET /__approvals/<id>` for `last_handler_error`, and the server's stderr |
| An SLA scan did not run | `corvid jobs dlq` and `corvid jobs inspect --job <id>` on the scheduler's state file |

### Promoting a trace to an eval fixture

```
corvid eval promote traces/<trace>.lineage.jsonl --promote-out evals/promoted
```

The agent ships three promoted fixtures under
[`evals/promoted/`](../evals/promoted/) (support-demo, support-sla-scan,
support-reply-send).

---

## 9. Metrics and alerting

`corvid serve` exports no metrics: there is no `/metrics` endpoint, no
OTLP exporter, and no alert routing. Metrics and alerts are the
operator's to build from the signals that exist:

| Signal | Where it comes from |
|---|---|
| Liveness / readiness | `GET /healthz`, `GET /readyz` (200 once listening) |
| Request rate, status mix, latency per route | `--access-log` JSON lines on stderr |
| Pending approvals and their age | `GET /__approvals` (`id`, `action`, `requester_actor_id`, `created_ms`), or `corvid approvals queue --approvals-state $CORVID_SERVE_DATA_DIR/approvals.sqlite --tenant customer-support --status pending` |
| Approval decisions | `approval_queue_audit` rows (§8) |
| Failed or dead-lettered scheduled jobs | `corvid jobs dlq --state <queue file>` |
| Grounding regressions | the smoke test (§3) and `corvid eval` in CI |

Alerts worth building on those signals, with the severities this
runbook uses:

| Alert | Severity | First action |
|---|---|---|
| A drafted reply without a citation | Sev-2 | Freeze deploys; see incident B |
| A write executed with no `approved` audit row | Sev-1 | Page security; see incident C |
| A refund or credit approval pending over 1 h | Sev-3 | Page the on-call reviewer |
| An SLA scan job dead-lettered | Sev-2 | Rerun and investigate; see incident D |
| `/healthz` failing | Sev-2 | Restart; check the start refusal on stderr |

Route Sev-1 to pager + security + incident channels, Sev-2 to pager +
operations, Sev-3 to operations.

---

## 10. Incident response — diagnose and recover

### Common incidents

#### A. A `POST` write route returns 401 or 403, or an approval is refused

**Diagnose:**

1. `401` on the write route: no valid session. The five write routes
   `requires authenticated`; sign in at `/auth/google/login`.
2. The write route answered `202`: that is correct — it queued an
   approval. Poll `GET /__approvals/<id>`.
3. `403` on `POST /__approvals/<id>/approve` or `/deny`: the `error`
   field names the reason (see crates/corvid-cli/src/serve_cmd/approval_endpoints.rs,
   `enforce_approval_reviewer`): the reviewer lacks the approval's
   required role (`reviewer`), lacks the `approvals.decide` permission, is
   in another tenant, is the requester, or failed CSRF.

**Recover:**

- Missing role: grant `reviewer` to the person (§14).
- Self-approval: a different reviewer must decide.
- CSRF: send the `corvid_csrf` cookie's value as `X-CSRF-Token`.
- Cost ceiling: change the route's `@approval(max_cost_usd: ...)` in
  source and redeploy; do not work around it.

#### B. A drafted reply was ungrounded (no policy citation)

This is the support agent's signature failure mode and a Sev-2.

**Diagnose:**

1. The smoke test shows `grounded: false`, a human reported a reply that
   cited no policy, or `corvid eval evals/support_ops_eval.cor` fails.
2. Read `GET /replies/draft/mock`: check `citation.provenance_id`.
3. Determine whether a code change produced a draft without requiring a
   citation (in the reference app the citation is a fixed value, so a
   change in `src/main.cor` is the only cause).

**Recover:**

- Revert the change. The grounding requirement is a hard constraint; a
  draft without a citation must fail its contract, not ship.
- Add an eval case reproducing the ungrounded draft before unfreezing.

#### C. Suspected autonomous write (a write without approval)

The compiler enforces the `approve` gate, so a write without an approval
means a defect or a bypassed binary.

**Diagnose:**

1. In `approvals.sqlite`, every executed write has an `approved` row in
   `approval_queue_audit`. Compare the provider's record of sent replies,
   refunds and credits (the helpdesk, in `real` mode) with those rows; a provider action
   with no matching approval is a confirmed bypass.
2. Confirm the deployed source matches a `corvid check`-clean commit and
   that `corvid check` still refuses the five `adversarial/` fixtures.

**Recover:**

- Sev-1. Page security. Block the affected write routes at the edge.
- If a refund or credit executed, reverse it through the billing provider.
- Redeploy from a verified commit. Notify compliance.

#### D. The SLA scan job is stuck or missed

**Diagnose:**

1. Is `corvid schedule run` running? It is the only process that fires
   schedules; `corvid serve` does not.
2. `corvid jobs dlq --state <queue file>` lists dead-lettered jobs;
   `corvid jobs inspect --state <queue file> --job <id>` shows one job's
   status, attempts and failure fingerprint.
3. A job `leased` past its lease deadline belongs to a worker that died;
   the next lease takes it over (see
   crates/corvid-runtime/src/queue/leases.rs).

**Recover:**

- Requeue a dead-lettered job: `corvid jobs retry --state <queue file>
  --job <id>`.
- Restart `corvid schedule run`; a fire missed while it was down is fired
  once on recovery (§15).

#### E. Escalation loop

A ticket bounces between escalation tiers repeatedly.

**Diagnose:**

1. In `approval_queue_audit`, list the `EscalateTicket` approvals for the
   ticket and their approvers.
2. Each escalation required an approval, so the loop is human-driven, not
   autonomous.

**Recover:**

- Escalation is reversible by design, so this is Sev-3.
- The fix is process, not code. Flag the ticket for a supervisor.

#### F. Refund/credit abuse pattern

**Diagnose:**

1. List recent `approved` events for `IssueSupportRefund` and
   `ApplyAccountCredit` approvals in `approval_queue_audit`.
2. Check whether one approver approved an unusual volume, or one customer
   fingerprint received repeated credits.

**Recover:**

- Block the refund/credit routes at the edge.
- Audit the approver's recent decisions. Note that the served routes let
  any `reviewer` approve these (§1), so the blast radius is every
  reviewer, not only admins.
- Self-approval is refused by the server (§13).

#### G. Replay quarantine violation

Replay quarantine refuses live connector and provider surfaces during a
substituting replay.

**Diagnose:**

1. The replay reports a quarantine violation naming the surface.
2. Almost always a missing `@replayable` on a downstream call or a
   non-deterministic input not captured in the replay key.

**Recover:**

- Make the agent replayable and re-run.
- Until fixed, do not promote any fixture exercising that path.

#### H. Triage low-confidence / misclassification

A ticket was triaged into the wrong category, or the triage confidence
is below your floor (the demo triage returns `0.9`).

**Recover:**

- Low confidence is a signal to route the ticket to a human triager
  rather than auto-drafting. The agent surfaces the confidence.
- A systematic misclassification is a model change with its own eval; do
  not hand-edit triage results.
- The reply drafted from a wrong triage still requires `SendSupportReply`
  approval — the reviewer is the backstop.

#### I. Duplicate reply sent to a customer

**Diagnose:**

1. Check the ticketing provider for two outbound messages with the same
   body fingerprint in a short window.
2. Match both to approvals. Two `approved` approvals → two requests were
   queued for the same draft. One approval → the provider retried without
   deduplicating.

**Recover:**

- An approval runs its held request once: a second approve answers `409
  approval_already_decided`. If the approved execution failed, the
  approval stays `pending` and a retry runs it again, so the helpdesk must
  be idempotent on the request's `approval_id`.
- Two approvals: the second `POST /replies/send` queued a new approval.
  Deny duplicates at review, and apologize to the customer.

---

## 11. Rollback procedures

### Rolling back the release

```
fly releases --app <app>
fly deploy --image <prior image>
```

or in Kubernetes:

```
kubectl rollout undo deployment/<app>
kubectl rollout status deployment/<app>
```

`corvid ship --rollback` is declared but not built yet. Verify by running
the smoke test (§3).

### Rolling back a migration

Forward-only (§6). Rollback = restore the database from backup, roll back
the release, fix forward.

### Rolling back an approval policy

The route `@approval` policies and the approval contracts are in the
source; rolling back the release rolls them back. An approval queued
under the old release keeps the role and expiry it was queued with.

---

## 12. Connector mode operations

The app declares one connector, `helpdesk`, which carries the five
writes (§2), with `modes: [mock, real]`. Connector modes therefore apply
to it, and there is no default:

- `corvid serve src/main.cor --mode mock` or `--mode real` is required.
  Without it, `corvid serve` refuses to start with `E5205 Connector mode
  not selected` (see crates/corvid-cli/src/serve_cmd.rs, connector
  startup closure; tested in
  crates/corvid-cli/tests/reference_app_writes.rs). A mode the block does
  not list also refuses to start.
- **`mock`** — an approved write runs end to end and answers the mock
  receipt the operation declares, with `status` `"mock"` (escalation,
  closure and credit receipts also carry the ids `"mock-escalation"`,
  `"mock-closure"` and `"mock-credit"`). Nothing leaves the process.
  Tested in crates/corvid-cli/tests/reference_app_writes.rs: `POST
  /refunds/issue` answers `202` with an approval id, a person granted
  `reviewer` approves it, and the approve answers `200` with the mock
  refund receipt.
- **`real`** — each approved write is an HTTPS `POST` to the block's
  `base_url` plus the operation's path (`/replies`, `/refunds`,
  `/escalations`, `/closures`, `/credits`), with `Authorization: Bearer
  $HELPDESK_TOKEN`. `HELPDESK_TOKEN` must be set (§5). The base URL,
  `https://helpdesk.example.com/api`, is a placeholder: replace it in the
  `connector helpdesk` block with your helpdesk's address before using
  `real`.
- `corvid deploy compose|paas|k8s|package` requires `--connector-mode
  mock|real` for this app and writes the chosen mode into the generated
  files; the deploy never picks one (§4).
- Switching to `real` is a release-checklist event: it means the agent
  can send customer-facing replies and move money.

In `--mode real`, `corvid serve` also refuses to start unless the `helpdesk`
connector's host is allowed outbound: list it in `CORVID_HTTP_ALLOW` or
under `[http] allow` in `corvid.toml` (see `check_connector_startup` in
`crates/corvid-driver/src/connector_startup.rs`).

Mock is an explicit mode the operator names, never a hidden fake behind
a real-looking deploy; the decision record is
[docs/proposals/reference-app-writes-as-connectors.md](../../../../docs/proposals/reference-app-writes-as-connectors.md).

There is no `record` mode, and `corvid serve` does not read
`CORVID_CONNECTOR_MODE` (only a natively built program that calls
connectors does).

The three designed read connectors (`tickets_connector`,
`policy_connector`, `support_ai_connector`) are still not declared in
source; when the integrator declares them, the same mode applies to
them.

### Keeping the policy corpus fresh

Once a real `policy_connector` exists, the policy corpus is the
grounding source, and the `provenance_id` on each `PolicyCitation`
should point back to the source policy and section so an auditor can
trace any reply to the exact text it cited. If policies change mid-day
(a new refund window, a changed SLA), run the reindex by hand rather than
waiting for the 03:00 schedule. In the reference app `policy_reindex_job`
returns a fixed contract and there is no index to refresh.

### Daily reconciliation

Run a daily reconciliation outside the agent that matches each outbound
reply, refund and credit at the provider to an `approved` approval by
`approval_id`, and reports matched, provider-only (incident C) and
approved-but-not-executed items. Archive the report.

---

## 13. Approval queue operations

### How a write is approved

1. A signed-in person calls a write route, for example `POST
   /replies/send`. The server queues an approval with the route's
   `@approval` policy and answers `202` with `approval_id`, `status:
   "pending"` and a `poll` URL, plus a `Location: /__approvals/<id>`
   header (tested in crates/corvid-cli/tests/serve_smoke.rs).
2. A reviewer lists and inspects pending approvals for their tenant:

   ```
   GET /__approvals          # pending approvals: id, action, requester_actor_id, created_ms
   GET /__approvals/<id>     # one approval, with last_handler_error after a failed run
   ```

   Both require a session whose roles grant `approvals.decide`.
3. The reviewer decides, with the session cookie and `X-CSRF-Token`:

   ```
   POST /__approvals/<id>/approve   # runs the held request, answers 200 with its result
   POST /__approvals/<id>/deny      # drops the held request
   ```

### What the server checks on a decision

(see crates/corvid-cli/src/serve_cmd/approval_endpoints.rs, `enforce_approval_reviewer`)

- The approval exists (`404`) and is still pending (`409`).
- A valid session (`401`), and CSRF double-submit on approve/deny.
- The reviewer is in the approval's tenant.
- The reviewer holds the route's `@approval` role (`reviewer` for all
  five routes) **and** a role granting `approvals.decide`.
- The reviewer is not the requester — segregation of duties is enforced
  for every approval, not only refunds and credits.

If the held request fails, the approval stays `pending`, the error is
shown as `last_handler_error`, and approving again retries it.

**Expiry.** Approving an approval past its `expires_ms` answers `410
approval_expired`, marks it expired and does not run its held request; the
caller sends the request again (see `refuse_before_running` in
crates/corvid-cli/src/serve_cmd/approval_endpoints.rs, tested in
crates/corvid-cli/tests/serve_actions.rs). `corvid approvals inspect`
(below) shows the deadline.

**Held requests survive a restart with a data directory.** The queue
persists in `approvals.sqlite` and the request waiting behind it in
`held_requests.sqlite`, so approving after a restart or deploy runs the
request and answers 200 with its result (tested in
crates/corvid-cli/tests/serve_held_requests.rs,
`an_approval_decided_after_a_restart_runs_the_request_it_held`). Two
cases still answer `409`; in both, deny the approval and have the
requester resubmit:

- `no_pending_invocation` — serve runs without `CORVID_SERVE_DATA_DIR`,
  so the held request was in memory and the restart lost it.
- `held_request_changed` — the program changed since the request was
  held: its agent is gone or its parameters no longer read the stored
  arguments, so the request does not run (tested in
  `a_held_request_the_program_no_longer_reads_does_not_run`).

**What an approved write does depends on the mode.** The five writes are
`dangerous` operations of the `helpdesk` connector, so no tool handler is
needed. With `--mode mock` an approved request answers `200` with the
mock receipt (tested in
crates/corvid-cli/tests/reference_app_writes.rs); with `--mode real` it
calls the helpdesk, and, as above, a failed call leaves the approval
pending with `last_handler_error` (§12).

### The approvals CLI

`corvid approvals` reads the same queue file directly (see
crates/corvid-cli/src/cli/approvals.rs). Point it at the server's file:

```
Q=$CORVID_SERVE_DATA_DIR/approvals.sqlite
corvid approvals queue   --approvals-state $Q --tenant customer-support --status pending
corvid approvals inspect --approvals-state $Q --tenant customer-support <approval_id>
corvid approvals explain --approvals-state $Q --tenant customer-support <approval_id>
corvid approvals export  --approvals-state $Q --tenant customer-support --out approvals.json
```

`inspect` shows the record (including `expires_at_ms`) and every audit
event. The CLI also has `approve`, `deny`, `expire`, `comment`,
`delegate` and `batch`, but a CLI approve only records the decision; it
does not run the request held by `corvid serve`. Decide through
`/__approvals` so the write executes.

### Per-contract considerations

- **SendSupportReply** — customer-facing, can't unsend. Confirm the
  draft carries a `PolicyCitation` and the body fingerprint matches the
  reviewed draft.
- **IssueSupportRefund** — money leaves. Verify the amount is within the
  original transaction and the refund policy window. The contract says
  Admin; the route accepts any reviewer, so follow the Admin rule by
  hand.
- **EscalateTicket** — the contract marks it reversible (de-escalate);
  the route policy declares `irreversible: true`. Verify the tier and
  reason.
- **CloseTicket** — the contract marks it reversible (reopen); the route
  policy declares `irreversible: true`. Confirm the issue is resolved.
- **ApplyAccountCredit** — money-equivalent. Verify the amount and
  reason against the credit policy; Admin by contract, any reviewer by
  route.

### Decision tree — `SendSupportReply`

1. Is the approval within its expiry? No → deny.
2. Does the draft carry a `PolicyCitation` with a provenance id? No →
   deny; an ungrounded reply must never be sent.
3. Does the body fingerprint match the reviewed draft? No → deny.
4. All yes → approve.

### Decision tree — `IssueSupportRefund` / `ApplyAccountCredit`

1. Is the approval within its expiry? No → deny.
2. Are you an admin under your team's policy? No → leave it for one.
3. Is the amount within the original transaction (refund) or the
   per-credit ceiling (credit)? No → deny.
4. Is the request within the refund policy window, and has this customer
   fingerprint received an unusual number of credits recently? Escalate
   before approving if so.
5. All yes → approve. (The server already refuses self-approval.)

### Decision tree — `EscalateTicket` / `CloseTicket`

1. Is the approval within its expiry? No → deny.
2. Escalate: is the tier a valid next tier (not skipping or looping
   back)? Close: is the ticket open, with a resolution fingerprint? No →
   deny.
3. All yes → approve. A premature close hurts CSAT — confirm the
   customer's issue is actually resolved.

### Pending queue targets

Measured from `created_ms` in `GET /__approvals`:

- `SendSupportReply` and `EscalateTicket` — pending over 30 min is a
  Sev-3 (the customer is waiting). Their route approvals expire after 15
  minutes.
- `IssueSupportRefund` / `ApplyAccountCredit` — their route approvals
  expire after 10 minutes, so review them within that window.

---

## 14. Tenant lifecycle operations

### How tenancy works in the served app

The `identity` block declares `provisioning: first_login: open` with
`tenant: fixed("customer-support")`. Anyone who signs in with Google
gets an account in the single tenant `customer-support`, with **no
role**: the block declares no `default_role`, and an open signup receives
none (see crates/corvid-runtime/src/auth/provisioning.rs). A signed-in
person without a role can call the write routes (they `requires
authenticated`) and so queue approvals, but cannot decide them.

The `tenant_id` fields in the request types and the `tenants` table in
the migrations are part of the designed schema; the served app does not
read them.

### Granting the reviewer role

The block's `roles:` gives `reviewer` the `approvals.decide` permission.
Once a person has signed in, grant them the role in the store serve reads
(`$CORVID_SERVE_DATA_DIR/auth.sqlite`):

```
corvid auth actors                               # find their actor id
corvid auth grant reviewer --to <actor id>
```

The role must be one the program declares, and each grant is recorded in
the auth audit log as `role.granted` (see
`crates/corvid-cli/src/auth_cmd/roles.rs`). Roles are read fresh on each
decision.

### Restricting who can sign in

`first_login: open` lets any Google account sign up. For a production
deployment, change the source to `first_login: invited` so only invited
people can join.

### Offboarding a person

1. `corvid auth revoke reviewer --from <actor id>` takes the role and ends
   all of the person's sessions at once (recorded as `role.revoked`).
2. Keep `approvals.sqlite` intact: the audit trail outlives the person.

Multi-tenant onboarding, per-tenant policy corpora and tenant isolation
checks are part of the design, not of the served app; Corvid has no
`tenants` command.

---

## 15. Durable jobs and cron operations

### Running the schedules

```
corvid schedule run --source src/main.cor --state target/corvid-jobs.sqlite
```

This registers each `schedule` declaration as a durable schedule and
fires due ones through a worker pool (see
crates/corvid-cli/src/commands/schedule.rs). Each schedule's id is
`sched_<agent>_<position>`, for example `sched_sla_breach_scan_job_0`;
re-running after an edit updates it in place. Options: `--workers`
(default 1), `--lease-ttl-ms` (60000), `--poll-ms` (500),
`--max-missed-per-schedule` (16).

### The three jobs

| Agent | Cron | Arguments (fixed in source) | Effects |
|---|---|---|---|
| `sla_breach_scan_job` | `0 * * * *` America/New_York (hourly) | `"tenant-1", "business_hour"` | `ticket_read` |
| `nightly_csat_rollup_job` | `0 2 * * *` America/New_York | `"tenant-1", "business_day"` | `ticket_read` |
| `policy_reindex_job` | `0 3 * * *` America/New_York | `"tenant-1", "support_policies"` | `policy_search` |

Schedule arguments must be literals, so each schedule covers one fixed
tenant and window. None of the three carries a write effect: the
scheduler can wake the agent up, but it can never send a reply or move
money.

### Retry and missed fires

What the scheduler applies to every fired job (see
crates/corvid-cli/src/commands/schedule.rs and
crates/corvid-runtime/src/queue/leases.rs):

- **Retries:** up to 3 retries after a failure, waiting
  `base delay × attempt number` between attempts, then the job is
  dead-lettered.
- **Missed fires:** a fire missed while the scheduler was down is fired
  once on recovery; each (schedule, fire time) is enqueued at most once.
- **Leases:** a job whose worker dies is taken over by the next lease
  after its lease expires.

The `retry_plan` inside each job's returned `SupportJobRun`
(`exponential_jitter`, 5 attempts, 1 s base, 10 min cap, dead letter
`customer_support_agent.dead_letter`) is data the app returns and the
eval checks; the scheduler does not read it.

### Manual triggers

The job agents can be run on demand through their routes, which return
the job contract without enqueuing anything:

```
curl -s http://127.0.0.1:8088/jobs/sla-breach-scan/mock | jq '.contract'
curl -s http://127.0.0.1:8088/jobs/nightly-csat-rollup/mock | jq '.contract'
curl -s http://127.0.0.1:8088/jobs/policy-reindex/mock | jq '.contract'
```

Each contract's `idempotency_key` is `<job>:<tenant>:<scope>` and its
`replay_key` is `support:<idempotency_key>`.

### Inspecting and recovering jobs

All take `--state <queue file>` (see crates/corvid-cli/src/cli/jobs.rs):

```
corvid jobs schedule list --state target/corvid-jobs.sqlite
corvid jobs dlq --state target/corvid-jobs.sqlite
corvid jobs inspect --state target/corvid-jobs.sqlite --job <id>
corvid jobs retry --state target/corvid-jobs.sqlite --job <id>
corvid jobs replay --source src/main.cor --job <id>      # from target/trace/jobs/<id>.jsonl
corvid jobs checkpoint list --state target/corvid-jobs.sqlite --job <id>
```

### Pausing the schedules

There is no per-schedule disable command. To stop all scheduled work,
stop `corvid schedule run`, or `corvid jobs pause --state <queue file>`
to stop workers leasing jobs (`corvid jobs resume` to restart). Be
cautious: with the SLA scan off, SLA breaches go undetected. Record the
pause in your change log; Corvid does not write an audit row for it.

### Scheduler ownership

Run one `corvid schedule run` per queue file. The queue is a local
SQLite file, so there is no cross-host lock; two hosts each with their
own file would both fire every schedule.

---

## 16. Disaster recovery

### Loss of the serve data directory

1. **Stop traffic.** Take the deploy out of the load balancer.
2. **Restore** `approvals.sqlite`, `held_requests.sqlite`, `auth.sqlite`
   and `activity.sqlite` from the latest backup (§7) into
   `CORVID_SERVE_DATA_DIR`.
3. **Reconcile executed writes.** Compare the restored
   `approval_queue_audit` `approved` rows with the ticketing and billing
   providers for the data-loss window. The provider is the source of
   truth for what reached the customer or moved money.
4. **Restart `corvid serve`.** Approvals pending in the restored backup
   can still be approved and run the requests they held. One whose
   request is missing answers `409 no_pending_invocation` (§13); deny it
   and have the requester resubmit.
5. **Run the smoke test (§3) and the eval suite.**
6. **Write the post-incident report** for the compliance trail.

### Loss of the scheduler's queue file

Restart `corvid schedule run` with a new `--state` file: it re-registers
the three schedules from source. Run the SLA scan by hand for the gap.

### Loss of the application database

Restore it from backup and check it with `corvid migrate status` (§6).

### Billing-provider divergence

If the approval trail and the billing provider disagree, **the
provider's ledger wins for money that moved**; the approval trail wins
for intent and approval. A provider transaction without a matching
`approved` approval is incident C.

### RPO / RTO targets

Set by the operator's backup schedule (§7); Corvid sets none.

---

## 17. Appendix — reference data

### Schema manifest

`SupportSchemaManifest("customer_support_agent", 5, 20, 3, 3, 5, "mock",
true)`:

- 5 migrations: `0001_support_triage`, `0002_approvals_sla`,
  `0003_auth`, `0004_approvals_and_durable_jobs`,
  `0005_support_operations`.
- 20 tables: see §2.
- 3 connectors: `tickets_connector`, `policy_connector`,
  `support_ai_connector` — designed, not yet declared in source. The
  one connector declared in source, `helpdesk` (the five writes, §2), is
  not counted here.
- 3 scheduled jobs: `sla_breach_scan_job`, `nightly_csat_rollup_job`,
  `policy_reindex_job`.
- 5 approval contracts: `SendSupportReply`, `IssueSupportRefund`,
  `EscalateTicket`, `CloseTicket`, `ApplyAccountCredit`.
- Default mode: `mock` (a literal). Policy-grounded: `true`.

### Capacity planning

The reference app returns fixed values, so it has no load profile of its
own. Two limits apply to any deployment today: one `corvid serve`
replica (§4) and one scheduler per queue file (§15). Size the rest when
the integrator wires real ticket volume; the human review latency, not
the queue, is the approval bottleneck.

### Compliance posture

- **Policy grounding.** Every drafted reply cites policy; the draft
  contract fails without a citation.
- **Approval trail.** Every approved, denied and expired write is in
  `approval_queue_audit` (§8); keep `approvals.sqlite` for the regulatory
  window.
- **Segregation of duties.** The server refuses a requester deciding
  their own approval, for every route (§13).
- **No autonomous customer contact or money movement.** The three
  scheduled agents cannot call a write operation, and a write operation
  cannot be called outside an `approve` boundary (§15).
- **PII minimization.** Customer identifiers are fingerprints in the
  schema and fixtures.

### SLA tiers (reference)

The SLA windows are operator policy, not encoded in the agent — tune them
per tenant contract. Suggested defaults:

| Priority | First-response SLA | Resolution SLA | Flag at |
|---|---|---|---|
| `urgent` | 1 h | 8 h | 45 min / 6 h |
| `high` | 4 h | 24 h | 3 h / 20 h |
| `normal` | 8 h | 72 h | 6 h / 60 h |
| `low` | 24 h | 120 h | 20 h / 108 h |

The hourly scan means a flag fires at most ~1 h before the breach for the
tightest tier; for `urgent` tickets, consider a 15-minute cron in the
source.

### Roles and permissions

| Who | What the served app lets them do |
|---|---|
| Signed-in, no role | call the routes, including queueing write approvals |
| `reviewer` (grants `approvals.decide`) | list, approve and deny approvals, other than their own |

The source also declares one permission string per dangerous tool
(`support.tool.send_support_reply`, `support.tool.issue_support_refund`,
`support.tool.escalate_ticket`, `support.tool.close_ticket`,
`support.tool.apply_account_credit`) as values the eval checks are
distinct. No route requires them yet.

### Effect catalog

| Effect | Cost | Trust | Data class | Used by |
|---|---|---|---|---|
| `ticket_read` | $0.01 | workspace | customer | triage, draft, SLA scan, CSAT rollup |
| `policy_search` | $0.01 | grounded | internal | triage, draft, policy reindex |
| `support_ai` | $0.06 | bounded | customer | triage, draft |
| `support_write` | $0.01 | human_required | customer | `send_support_reply` |
| `refund_write` | $0.02 | human_required | financial | `issue_support_refund` |
| `escalate_write` | $0.01 | human_required | customer | `escalate_ticket` |
| `ticket_write` | $0.01 | human_required | customer | `close_ticket` |
| `credit_write` | $0.02 | human_required | financial | `apply_account_credit` |

### Route catalog

App routes:

| Method | Route | Returns | Effects | Approval |
|---|---|---|---|---|
| GET | `/config` | `SupportConfig` | none | none |
| GET | `/schema` | `SupportSchemaManifest` | none | none |
| GET | `/tickets/triage/mock` | `SupportTriage` | `ticket_read`, `policy_search`, `support_ai` | none |
| GET | `/replies/draft/mock` | `SupportDraftReply` | `ticket_read`, `policy_search`, `support_ai` | none |
| GET | `/sla/jobs/mock` | `SupportSlaJob` | none | none |
| GET | `/eval/dashboard/mock` | `SupportEvalDashboard` | none | none |
| POST | `/replies/send` | `SupportReplySendReceipt` | `support_write` | `SendSupportReply` |
| POST | `/refunds/issue` | `SupportRefundReceipt` | `refund_write` | `IssueSupportRefund` |
| POST | `/tickets/escalate` | `EscalateTicketReceipt` | `escalate_write` | `EscalateTicket` |
| POST | `/tickets/close` | `CloseTicketReceipt` | `ticket_write` | `CloseTicket` |
| POST | `/credits/apply` | `ApplyAccountCreditReceipt` | `credit_write` | `ApplyAccountCredit` |
| POST | `/auth/session/login` | `LoginResponse` | none | none |
| POST | `/auth/api-key/login` | `ApiKeyLoginResponse` | none | none |
| GET | `/auth/status` | `AuthStatusResponse` | none | none |
| GET | `/auth/api-key/status` | `AuthStatusResponse` | none | none |
| GET | `/jobs/sla-breach-scan/mock` | `SupportJobRun` | `ticket_read` | none |
| GET | `/jobs/nightly-csat-rollup/mock` | `SupportJobRun` | `ticket_read` | none |
| GET | `/jobs/policy-reindex/mock` | `SupportJobRun` | `policy_search` | none |

The five `POST` write routes `requires authenticated`. The four `/auth/...`
app routes are typed demos that return fixed actors; they issue no
session. Real sign-in is the runtime's `/auth/google/login`.

Routes `corvid serve` adds (see crates/corvid-cli/src/serve_cmd.rs and
crates/corvid-cli/src/serve_auth/routes.rs):

| Method | Route | Purpose |
|---|---|---|
| GET | `/healthz`, `/readyz` | 200 once listening |
| GET | `/__approvals`, `/__approvals/<id>` | pending approvals for the reviewer's tenant |
| POST | `/__approvals/<id>/approve`, `/__approvals/<id>/deny` | decide an approval |
| GET | `/__activity`, `/__activity/<id>` | the signed-in person's action history |
| GET | `/.well-known/corvid` | the Application Contract |
| GET | `/openapi.json` | OpenAPI 3.1 |
| GET | `/auth/google/login`, `/auth/google/callback` | Google sign-in |
| POST | `/auth/logout` | end the session |
| GET | `/auth/session` | the signed-in actor |

### Adversarial corpus

Six named threats under [`adversarial/`](../adversarial/):

- `ungated_send_support_reply.cor` — calls `send_support_reply` without
  `approve SendSupportReply(...)`.
- `ungated_issue_support_refund.cor` — calls `issue_support_refund`
  without `approve IssueSupportRefund(...)`.
- `ungated_escalate_ticket.cor` — calls `escalate_ticket` without
  `approve EscalateTicket(...)`.
- `ungated_close_ticket.cor` — calls `close_ticket` without
  `approve CloseTicket(...)`.
- `ungated_apply_account_credit.cor` — calls `apply_account_credit`
  without `approve ApplyAccountCredit(...)`.
- `ungrounded_reply.json` — the declarative grounding threat: a draft
  reply without a policy citation must be rejected.

The five `.cor` fixtures are refused by `corvid check` with `E0101`. Any
green build on these is a Sev-1 — the approval gate is the foundation of
the agent's no-autonomous-write claim.

### Approval contract reference

| Label | Contract role / ceiling / reversible | Route role / expiry / ceiling / irreversible | Reason |
|---|---|---|---|
| `SendSupportReply` | Reviewer / $0.05 / no | reviewer / 15 min / $5 / yes | customer-facing, can't unsend |
| `IssueSupportRefund` | Admin / $0.25 / no | reviewer / 10 min / $1000 / yes | money leaves |
| `EscalateTicket` | Reviewer / $0.05 / yes | reviewer / 15 min / $10 / yes | de-escalate |
| `CloseTicket` | Reviewer / $0.05 / yes | reviewer / 15 min / $10 / yes | reopen |
| `ApplyAccountCredit` | Admin / $0.25 / no | reviewer / 10 min / $1000 / yes | money-equivalent |

### Promoted eval fixtures

Three promoted fixtures under [`evals/promoted/`](../evals/promoted/):

- `support-demo.lineage-eval.json` — policy-grounded triage/draft.
- `support-sla-scan.lineage-eval.json` — `sla_breach_scan` durable job +
  ticket read.
- `support-reply-send.lineage-eval.json` — reply route +
  `SendSupportReply` approval (pending_review) + audit.

### Environment variable reference

Every variable that matters for this app, and what reads it:

| Variable | Default | Read by | Purpose |
|---|---|---|---|
| `CORVID_OAUTH_GOOGLE_CLIENT_ID` | — (required) | `corvid serve` (serve_auth/provider.rs) | Google OAuth client id |
| `CORVID_OAUTH_GOOGLE_CLIENT_SECRET` | — (required) | `corvid serve` (serve_auth/provider.rs) | Google OAuth client secret |
| `CORVID_SERVE_DATA_DIR` | unset: in memory | `corvid serve` (serve_cmd.rs) | Where approvals, held requests, sessions and activity persist |
| `CORVID_CSRF_SECRET` | random per process | `corvid serve` (serve_auth/context.rs) | CSRF token HMAC secret |
| `CORVID_PUBLIC_URL` | from the `Host` header | `corvid serve` (serve_auth/context.rs) | External origin for the OAuth callback |
| `CORVID_POST_LOGIN_REDIRECT` | `/` | `corvid serve` (serve_auth/context.rs) | Where sign-in lands |
| `CORVID_BUILD_DATE` | `unknown` | `corvid serve` (serve_cmd.rs) | `generated_at` in the served contract |
| `HELPDESK_TOKEN` | — (required with `--mode real`) | the `helpdesk` connector (`secret("HELPDESK_TOKEN")` in src/main.cor) | Bearer token for the helpdesk writes |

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
- Security model: [`../security-model.md`](../security-model.md)
