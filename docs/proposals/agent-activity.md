# Visible agent activity: an action's history a person can reload and undo

**Status:** proposed 2026-11-30, backend and AI session, for frontend work order item 3 ("Visible agent activity", [frontend roadmap](../frontend-roadmap.md#active-frontend-work-order)) and platform item B27. No new syntax. It reuses:

- the action catalog;
- assistant confirmation (B10) and grants (B11);
- the approval queue;
- row revisions and `Conflict<T>` (B09);
- the effect system's `reversible` dimension.

## What a person sees

On the board, a person reloads the page and sees, for each action taken in their name:

- **who asked:** they did, or an assistant under a named grant;
- **what was asked:** the action and its inputs;
- **what they decided:** confirmed or declined, when an assistant needed their confirmation;
- **what a reviewer decided:** approved or denied, when the action needs approval;
- **what happened when it ran:** succeeded, failed with its declared error, or was refused.

These are kept apart, so "Ana confirmed the move, and the move failed because Bo changed the card" reads as exactly that, never as "approved". A reversible change offers **Undo**.

## Interface

All routes are same-origin and private (`Cache-Control: private, no-store`). Each is authorized afresh through the person's session.

### `GET /__activity`

Lists the signed-in person's own activity in their tenant, newest first, up to `?limit=` (default 50, at most 200) and before `?before=<id>`. Someone else's activity is never listed.

```json
{"activity": [{
  "id": "a3",
  "action": "move_card",
  "requested_by": {"kind": "assistant", "delegation": "d1", "label": "Desk assistant"},
  "on_behalf_of": "ana",
  "inputs": {"move": {"card": 7, "to": "Done", "position": 0, "revision": 3}},
  "requested_ms": 1764500000000,
  "confirmation": {"status": "confirmed", "by": "ana", "at_ms": 1764500004000},
  "approval": null,
  "execution": {"status": "failed", "at_ms": 1764500004100,
                "error": {"tag": "variant", "type": "Conflict", "variant": "Changed", "fields": [{"id": 7, "title": "Ship", "revision": 4}]}},
  "undo": null
}]}
```

- **`requested_by`:** `{"kind": "person"}`, or `{"kind": "assistant", "delegation", "label"}`.
- **`confirmation`:** `null` when none was needed. Otherwise `status` is `pending`, `confirmed`, `declined`, `expired` or `revoked`; when the grant was revoked before the person confirmed, the confirmation is dropped and answers `410`. While `pending`, it also carries `id`, the waiting request's ID that `POST /__confirmations/<id>/confirm` and `/decline` name, and `expires_ms`; both are gone once the person decides.
- **`approval`:** `null` when none was needed. Otherwise `{status, reviewer, at_ms}`, with `status` `pending`, `approved`, `denied` or `expired`.
- **`execution`:** one of:
  - `{"status": "pending"}`, while it waits or runs;
  - `{"status": "succeeded", "at_ms", "result"}`;
  - `{"status": "failed", "at_ms", "error"}`, where a declared error result is its JSON form and any other failure is `{"public": "..."}`;
  - `{"status": "refused", "at_ms", "reason"}`, for a check that stopped it before it ran;
  - `{"status": "cancelled", "at_ms", "reason": "the person who started the run stopped it"}`, for a run its person cancelled (`POST /runs/<run>/cancel`) before it ended, whether it stopped at its next call or was taken out of the queue.

  An action that answers a stream stays `pending` while its stream is sent, and is written once, when the stream ends, with `items_sent`, the number of items sent:
  - `{"status": "succeeded", "at_ms", "result": null, "items_sent"}` after the `completed` event; a stream has no single answer, so `result` is `null`;
  - `{"status": "failed", "at_ms", "error": {"public": "..."}, "items_sent"}` after the `failed` event, with that event's sentence;
  - `{"status": "cancelled", "at_ms", "reason": "the caller left before the stream ended", "items_sent"}` when the caller went away first.

  Both servers write it with `corvid_runtime::activity::Execution::streamed`. Under `corvid serve` it is built; a built server's half is the built server's work on the stream path.
- **`undo`:** `null` when the action cannot be undone or changed nothing. `{"available": false, "detail"}` when it wrote a row undo cannot put back, with the reason in plain words (a row holding a secret, or, for now, an embedding: see [undo of a row with an embedding](undo-of-a-row-with-an-embedding.md)); asking to undo it answers `422` with the same reason. Otherwise `{"available": true}` while it can be, or `{"status": "undone", "by", "at_ms"}`, or `{"status": "conflict", "at_ms", "current": [rows]}` after an undo that found a newer edit.

### `GET /__activity/<id>`

Returns one entry in the same shape. A missing entry, or one belonging to someone else, answers `404`.

### `POST /__activity/<id>/undo`

Undoes a succeeded, reversible change. It is a mutation, so it needs CSRF.

- `200` returns the updated entry, with `undo.status: "undone"`.
- `409` returns `{"tag": "variant", "type": "Conflict", "variant": "Changed", "fields": [current]}`, the same shape the action's own conflicts use. A newer edit is kept, never overwritten.
- `403` means the person may no longer call the action.
- `404` means the entry is not the caller's.
- `422` means the change is not reversible, or is already undone.

## How it works

- **One record per call.** Every action call, from any surface (a page, `/mcp`, a grant, a live action), writes one row to a durable store in the server's data directory (`activity.sqlite`). The row is updated as the call moves on. A confirmation, an approval and a run each update their own part, so the three never merge into one status. The record survives a restart, and pending confirmations move into the same store, so a restart no longer loses them.
- **Reversible means the effects say so.** An action is reversible when everything it can reach is reversible in the effect system. Its tools all declare `reversible: true`, or none run, and it writes only to tables. The compiler already composes this; the catalog carries it per action, so nothing new is written in source. An action that reaches an irreversible effect never offers undo.
- **What a change produced.** While a reversible action runs, its table writes are captured from the same commit records the live feed reads: for each row, the table, the key, the row before (none for an insert) and the revision after. A succeeded run stores them with its entry.
- **Undo rechecks everything.** The undo runs as the person, now. The action's own `requires` is checked fresh, so a revoked role or session refuses it. Each written row must still hold the revision the change produced. If any row holds a newer revision, nothing is restored, the newer edit is kept, and the answer is `Conflict.Changed` with the current rows. Otherwise each row is restored to its prior state, or removed if the change inserted it, in one transaction guarded by those revisions. The undo is recorded on the same entry.

## Three tiers

- **Backend:** one record per call, kept apart from traces, so it works under `traces: none`, which the board declares.
- **Frontend:** the board reads `/__activity` on load and after each action, and shows the three statuses side by side. Undo posts to the entry, and a `409` is shown the way the board already shows a move's conflict.
- **AI:** an assistant's calls are recorded under its grant's label, so the person sees what it did. The assistant gets no new route: undo is the person's.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| An `undo:` clause naming an inverse action | New grammar both sides parse, and the author must write and test a second action that can drift from the first. Restoring the rows the change wrote is exact for every table action, and needs nothing new. |
| Reading history from traces | The board declares `traces: none`, and a trace is a debugging record, not a person's authorized history. |
| One status per call | Merging confirmation, approval and execution is how "approved" came to hide a `Conflict`. |
| Undo without a revision check | It would overwrite the newer edit the person never saw. |

## Slices

- [x] AA-1. Built 2026-11-30.
  - **The store:** `corvid_runtime::activity::ActivityStore`, at `activity.sqlite` in the data directory.
  - **Recording:** `serve_cmd/activity_log.rs` records every call made for a signed-in person, from a page, `/mcp` with or without a grant, a confirmation and an approval. The confirmation, the approval and the execution are each set where they happen.
  - **Reads:** `GET /__activity` and `GET /__activity/<id>`.
  - **Proof:** `cargo test -p corvid-cli --test serve_activity`. A confirmed assistant request that then failed shows both apart, and the history is the same after a restart. Another person sees none of it, and revoked access is refused.
  - **Narrowed, and filed below as AA-1b:** a confirmation still waiting is held in memory, so a request pending at a restart cannot be confirmed afterward. Its record stays, `pending`.
- [x] AA-1b. Built 2026-11-30: a request waiting for its person is held in the activity store (`waiting_confirmation`), with its inputs as the action's own decoder reads them, so it survives a restart. A decision ends it once, and the in-memory map is gone. B11-4: a request made under a grant that was revoked or expired before the person decides answers `410` `grant_revoked` and is recorded `revoked`. Proof: `cargo test -p corvid-cli --test serve_activity`. Original plan: durable pending confirmations: a confirmation survives a restart and can still be confirmed, and one whose grant was revoked meanwhile is dropped and answers `410` (B11-4). Stronger than today's in-memory map, which loses a pending request at a restart.
- [ ] (Original AA-1 plan.) The activity store, and one record per call on every surface, with its three parts. Approval and confirmation update their part, pending confirmations become durable, and B11-4 is done as part of it. `GET /__activity` and `GET /__activity/<id>`. Proof: history survives a restart; a confirmed request shows a failed execution; revoked access is refused.
- [x] AA-2. Built 2026-11-30:
  - **Reversibility:** `corvid_ir::parallel_profile::agent_undo_profile` is the strict mode of the existing effect walk. It enters fan-out bodies, lambdas and `atomic:` blocks, and counts anything it cannot see as irreversible.
  - **Recording:** the interpreter records each table write of a reversible run into a `ChangeLog` (`interp/undo.rs`).
  - **Undo:** `corvid_vm::undo_changes` checks every row's revision and restores the rows in one transaction.
  - **The endpoint:** `POST /__activity/<id>/undo`.
  - **Narrowed:** a table with `Secret` columns never offers undo, since its public form hides the secret.
  - **Proof:**
    - `cargo test -p corvid-cli --test serve_activity_undo` with the board's `move_card`: restore, a newer edit kept as a `409` conflict, and refusal after revocation;
    - `--test serve_activity_undo_rows` with an expense tracker: insert and delete undone;
    - `cargo test -p corvid-driver --test undo_reversibility`: an irreversible tool, reached directly, in a fan-out or through a helper, rules undo out.
  - **Original plan:** reversibility in the catalog from the composed effects, the rows a reversible change produced, and `POST /__activity/<id>/undo` with the authority and revision checks. Proof with `move_card`: undo restores the card; a newer edit makes the undo a `409` and the edit is kept; undo after the role is revoked is `403`.
  Build plan, from reading the code on 2026-11-30:
  - **Capture.** Every committed table write goes through `Runtime::wrote`: `table_insert`, `table_save` and `table_delete` in `tables/recorded.rs`, with the row key and the revision it reached. A `ChangeLog` rides on the run's `Runtime`, as `RunProgress` does, and records each change: the database, the table, the key, the op, the revision after, and the row before. Insert has no row before, delete has the deleted row, and save reads the stored row first, only when a change log is attached.
  - **Reversibility.** `corvid_ir::parallel_profile` already folds a call's reachable tools into `reversible`. AA-2 adds `agent_effect_profile(ir, agent)` and gives each catalog entry `reversible`. The walk also has to count a connector, HTTP or email call as irreversible, since today it reads tools and prompts only, so an action that reaches one is never offered undo.
  - **Undo.** Changes are undone newest first, in one `atomic:` transaction. Each row is read, and a revision other than the change's `after` makes the whole undo `Conflict.Changed` with the current rows, restoring nothing. Otherwise an insert is deleted at `after`, and a save or delete is restored to its row before, guarded by `after`. The action's `requires` is checked for the caller first, through `enforce_route_policy`.
- [x] AA-3. Built 2026-12-04 (by the backend and AI session, at the owner's request, while no frontend session was running):
  - **The panel:** `ui.activity_history(title)` in `std:ui` places the person's history on any page. Its script, `activity-history.js`, is served by `corvid serve` with every action page. For each entry it shows who asked, what was asked (the inputs as a person reads them, without row revisions), and the person's decision, a reviewer's approval and the result, apart. It renders by DOM text, never markup from the entry.
  - **Deciding:** a waiting request offers Confirm and Decline through `/__confirmations/<id>/confirm|decline`, and a reversible change offers Undo through `POST /__activity/<id>/undo`. Each answer is put in words: a declined request, a confirmed call that failed, one that now waits for a reviewer, an expired request, a revoked grant, lost permission, and an undo that kept a newer edit.
  - **The page and the panel follow each other:** the board dispatches `corvid:action-completed` after a move, and the panel dispatches `corvid:activity-changed` after a decision, so each refreshes without a reload. Both also poll.
  - **Backend, found while building it:** a pending confirmation now carries the waiting request's `id` and `expires_ms`, so the page can decide it; before, only the assistant was told the request's ID. And a confirmation refused because the person lost the permission, or because the action is no longer offered or its inputs no longer read, now records the person's decision before the refusal; before, the request was spent but the history still said it was waiting.
  - **Proof:** `cargo test -p corvid-cli --test serve_activity`, and the board's hosted Edge check, `scripts/verify_project_board.py`: the history after the board's own moves and confirmed requests, decline, confirm with the board following, an undo refused by a newer edit that is kept, an undo that restores the card, a reload matched against `GET /__activity`, a viewer with no history, and a confirmation after the permission is gone.

## Non-scope

- Undoing a change whose effects reach outside the action's tables, such as an email sent or a payment made: such a change is irreversible, so its entry never offers undo.
- An assistant undoing on a person's behalf.
- Retention settings: the store keeps every entry until the data directory is cleared, for now.
