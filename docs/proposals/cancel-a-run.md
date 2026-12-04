# Cancelling a run

Status: proposed 2026-12-03. **Shared with frontend development:** this adds a request to the run protocol of [live fan-out progress](live-fan-out-progress.md), which pages call. It is built one working day after posting unless frontend development objects. Roadmap: launch track item 8, "whole-run cancellation".

## The problem

A person who starts "summarize these 40 documents" and sees, from the progress stream, that they picked the wrong folder cannot stop it. They can only wait for the run, and its model spend, to finish. The same holds for an overnight durable run and for an assistant that started a run on someone's behalf. The protocol has a receipt, a status read and a stream, but nothing to say "stop".

## The design

```text
POST /runs/r1/cancel
```

- **Who may cancel:** exactly who may read the run. That is the person and tenant who started it, through a session or an assistant grant that still covers the action, the same rule as `GET /runs/<run>` (`reader_is_starter`). Anyone else gets `404`, as for a read.
  - A session request needs the CSRF token, like any session POST.
  - An assistant may cancel a run it started under its grant. Cancelling is a way of stopping, so it needs no approval of its own.
- **What it does:**
  - **In-memory run:** no new branch starts, and each running branch is cancelled at its next point of waiting (a model or tool call, a timer).
  - **Durable run:** its queued or waiting job is cancelled in the queue, so no worker takes it again. A run that is running is cancelled as an in-memory run is.
- **What it never does:** undo. Steps that already happened stay done. In particular, the scheduling rule fan-out already has applies: a branch that reached an irreversible tool is never cancelled past it. What a cancelled run did is in its activity record, where an undoable action offers undo as it always does.
- **The answer:**
  - `202` with the run's current status, while cancellation is being carried out;
  - `200` once it has taken effect;
  - for a run that already ended, its final status with `200`, changing nothing. Cancelling twice is harmless.
- **What readers see:** the run ends `cancelled`, a state the snapshot already defines:
  - the status read has `"state": "cancelled"` and `"result": {"status": 499, "body": {"error": "cancelled", "detail": "the person who started this run cancelled it"}}`;
  - the stream's last snapshot carries `cancelled`, and the stream closes;
  - cancelled branches count in each group's `cancelled`, as a sibling's failure already does.
- **The contract:** each action with `progress` also lists `"cancel": "/runs/{run}/cancel"`, so a page and an assistant learn of it from the contract.

## The three tiers

- **Backend:** one cancel path for both run kinds, using the queue's existing `cancel` and the runtime's existing `Cancelled` state.
- **Frontend:** a progress view gains a Cancel button wired to one URL from the contract. The final state is already one the view renders.
- **AI:** an assistant that started a run on a person's behalf can stop it when the person says "never mind", through the same declared surface, and reports exactly what ran before it stopped.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| `DELETE /runs/r1` | A delete reads as "forget the run", but a cancelled run stays readable for its retention, with what it did. |
| Cancel by closing the stream | A page that is closed or loses its connection must not stop work. The protocol already says reopening reads the same handle. |
| Roll back what ran | Corvid does not hide a decision: steps that happened are recorded, and undo is per action, offered where an action declares it. |

## Slices

- [ ] CR-1. `POST /runs/<run>/cancel` for both run kinds, the `cancelled` end state with its result, and `cancel` in the contract's `progress`. Tests:
  - a running fan-out stops starting branches and ends `cancelled`;
  - a waiting durable run is cancelled in the queue and never runs again, across a restart;
  - another person gets `404`;
  - an ended run is unchanged;
  - an irreversible branch completes before the run ends.

## Non-scope

- Cancelling one branch of a fan-out.
- Undoing what a cancelled run did. That is agent activity's per-action undo.
