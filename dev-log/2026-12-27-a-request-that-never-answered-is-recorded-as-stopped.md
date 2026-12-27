# A request that never answered is recorded as stopped

2026-12-27. Readiness 424 and 426, the `corvid serve` half. The built server's half is open with the native session.

## What was wrong

A person's record of a call (`GET /__activity`) starts `pending`, and the run of the call ends it. Three things ended the run and not the record, so the record said `pending` for ever:

- the server's 30-second drain deadline passing with the call still running;
- the server's process being killed;
- on `corvid serve`, the caller closing its connection to a plain action, which drops the call's work.

## What was decided

The design and its alternatives are in [the proposal](../docs/proposals/a-request-that-never-answered-is-recorded.md). In short:

- **A record says `pending` only while something can still end it**: its person, a reviewer, the durable queue, or a request in a server that is alive.
- **A server knows by a mark, not a clock.** Each start of a server has an ID and holds a lock for as long as it runs; each record says which start last moved its call on. A lock that can be taken belongs to a process that is gone. So two live servers on one data directory never close each other's calls, and nothing waits out a timeout.
- **No new status.** The server stopping is `failed` with "the server stopped before this call answered". A caller leaving a plain action is `cancelled` with "the caller left before this call answered", the status a stream whose caller left already has.
- **A plain call belongs to its caller's connection, a run to its person.** A caller that leaves stops a plain call at its next step, which is what `corvid serve` already did, so no program changes meaning; a call that must finish is made as a run.
- **A stopping server records what it cuts off before it exits.** The start-time rule is the backstop for a kill.

## What changed

- `corvid_runtime::unanswered_calls` (new): `ServerStart`, `end_calls_of_ended_starts`, `end_calls_of`, `for_runner`. No interpreter in it, so a built server's parent process calls the same functions.
- `corvid_runtime::live_process` (new, extracted): the "is this process alive" lock that `approval_decider` carried. The decider is now a name and a directory over it. `forget_ended` removes the lock files killed processes leave.
- `corvid_runtime::activity`: a `held_by` column, added to an existing store when it is opened; `ActivityStore::held_by`, `hand_to_queue`, `unanswered_holders`, `end_unanswered_held_by`; `Execution::server_stopped` and `Execution::caller_left`.
- `corvid serve`: begins a start, opens its store for it, ends the calls of ended starts before it listens, ends its own at its stop, hands a durable run's record to the queue, and records a plain call whose run is dropped as its caller having left. A stream's ending is written only while its record is pending, so a stream cut off by the stop says the server stopped, not that its caller left.

## What I found on the way

- `approval_decider` already was the mechanism a server's start needs, under a narrower name, and `request_run` already used it for more than approvals. Extracted, not copied.
- A stopped `corvid serve` does not wait for runs started with `Prefer: respond-async`: once its connections have drained it exits and cuts them off. They are now recorded as stopped; waiting for them inside the deadline is filed.
- A route's handler (not an action) whose caller leaves is dropped by `corvid serve` and runs on in a built server. It has no record, so it is outside this change; filed.
- An approval that expires in the queue does not appear to reach the activity record of the call it held, which would then stay `pending` with its approval `pending`. Read in the code, not reproduced; filed to be checked.

## Tested

See the pull request for the result lines. In short: unit tests of the shared functions and of the extracted lock; through a real `corvid serve`, a call cut off at the drain deadline (read in the store before any restart, and after one), a server killed with `SIGKILL`, a record with no mark as an earlier release wrote it, a caller that closes its connection, and a second live server on the same data directory.

## Not tested

- A built server: it does not call these functions yet. `a_request_past_the_deadline_is_ended_alike_on_both_servers` holds its record at `pending` and says where to tighten it.
- Windows and macOS. The lock is `File::try_lock`, which the decider and held uploads already rely on there; the server tests here are Unix-only because they send signals.
- An earlier release's server still running on the same data directory while this one starts.
