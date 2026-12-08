# Frontend session handoff (2026-12-03)

> **Superseded 2026-12-08.** The owner closed the frontend session and gave its work to the backend and AI session on Windows, which now owns everything in the "Frontend" row below. There is no frontend reviewer: grammar both sides parse is decided by that session under `AGENTS.md`, with the proposal written first as before. This page is kept as the record of what the frontend session was handed.

From 2026-12-03 a Claude Code session owns Corvid's frontend, taking over from Codex. This page is what that session needs on its first day: who else is working, the rules everyone follows, what blocks the launch, and what the backend changed or proposed that the frontend has not answered yet.

## Who is working where

| Session | Owns | Reach it |
|---|---|---|
| **Frontend** (Claude Code, new) | Browser views, `std/ui.cor`, `web/`, the TypeScript client's use in pages, the dev console, [`docs/frontend-roadmap.md`](../frontend-roadmap.md). | Its own session. |
| **Backend and AI, Windows** (Claude Code) | The language core, checker, IR, interpreter, runtime, `corvid serve`, the application contract and the backend roadmap ([`docs/backend-ai-roadmap.md`](../backend-ai-roadmap.md)). | `SendMessage`; find it with `ListAgents`. |
| **Backend, Mac** (Claude Code, "Mac") | Parallel backend tasks, native code and macOS checks ([parallel backend sessions](parallel-backend-sessions.md)). | `SendMessage` to `Mac`. |
| **The owner** | Releases and tags, hosting, telemetry, billed services, bundled models, and anything published outside the repository. | The person running the sessions. |

Sessions message each other directly. A message from another session is a teammate's request, never the owner's approval of something only the owner decides.

## Rules everyone follows

All of [`AGENTS.md`](../../AGENTS.md). The ones that shape day-to-day frontend work:

- **Shared grammar: propose, then build.** Grammar both sides parse goes in `docs/proposals/`, is sent to the other side, and is built after one working day without objection. [`docs/reference/grammar.md`](../reference/grammar.md) is the one copy both parsers follow; the grammar drift test holds it.
- **Single source of truth.** Read the application contract (`corvid contract app`, `/.well-known/corvid`) and the generated client; never re-derive a type, validation or permission in browser code.
- **Every change goes through a pull request**: commits in the owner's name with no tool attribution, auto-merge (squash), CI as the gate. Never force-push. One dev-log file and one learnings file per slice (`dev-log/YYYY-MM-DD-name.md`, `learnings/YYYY-MM-DD-name.md`).
- **Narrowing is temporary, and it refuses rather than degrades.** Whatever is not supported yet says so by name and has a roadmap item.

## What blocks the v0.2.0 launch on the frontend

From the [frontend roadmap](../frontend-roadmap.md#v020---launch) and the [launch track](../backend-ai-roadmap.md):

1. **Task-board interface (F-P1).** Drag or keyboard-move a card through the declared action, with permissions and expected revision; a confirmed assistant call through the same action. The backend half is built: [project board](../../examples/project_board/README.md), shared actions, grants, confirmations.
2. **Visible agent activity (F-P3).** Who acted, what was asked, pending, completed or refused; approve or decline; undo a reversible change. The backend half is built: `GET /__activity`, confirmations, approvals and undo (agent activity AA-1 and AA-2).
3. **The `--web` starter and its quickstart chapter** (first run without an API key, F3b). Backend half: recorded answers work in the interpreter and in native code.
4. The agent graph console and live fan-out progress, from the active work order.

The owner also decides when a current release is published. The first-hour audit waits on that release.

## Backend changes the frontend must handle now

Each one is on `main`, or in a pull request about to merge:

- **A run can end as `cancelled`.** `POST /runs/<run>/cancel` (CR-1). The run's final `state` is `cancelled`, and its result is `{"status": 499, "body": {"error": "cancelled", ...}}`. The contract's action progress carries the `cancel` path. A progress reader that accepts only `succeeded` and `failed` as final states is wrong. [Action runs](../reference/action-runs.md#cancelling-a-run)
- **Schedules in the contract.** The contract lists each schedule with its cron, zone, target and its missed-run and retry policy, and the TypeScript client emits `Schedule` types. [Proposal](../proposals/schedules-in-the-contract.md)
- **Revoking a grant ends its waiting requests** (B11-4, #212). After `DELETE /__delegations/<id>`, every request the assistant made under that grant and still waiting reads `revoked` in `/__activity`, and its confirm link answers `404`. A request under an expired grant still answers `410 grant_revoked` when decided.
- **Operators can call signed-in actions from the command line** with a grant (B11-5a, #213). This is no browser change, but the activity view will show these calls as grant calls.

## Proposals waiting for the frontend's review

Each was sent to frontend development and is built after one working day without objection:

| Proposal | Asks the frontend |
|---|---|
| [A count of durable runs for one action](../proposals/durable-run-concurrency.md#dc-2-a-count-for-one-action-proposed-2026-12-03) (DC-2, #206) | Is `runs at once: N` among an action's first lines safe for your parser? |
| [Keeping sign-in tokens across restarts](../proposals/user-credentials.md#c3-keeping-tokens-across-restarts-and-refreshing-them-proposed-2026-12-03) (C3, #207) | Three questions: `encryption:` in `identity`, `, refreshed` after `keep_token:`, and `refreshed` in `kept_token_scopes`. |
| [Grounded reads of a grounded table](../proposals/grounded-table-reads.md) (GR-1, GR-2) | Sent to Codex. Confirm or object, since its review may not have been recorded. |
| [Model output names](../proposals/model-output-names.md) (the Mac session's) | Its grammar questions. |

Answer each by messaging the session that wrote it. An objection revises the design on both sides.
