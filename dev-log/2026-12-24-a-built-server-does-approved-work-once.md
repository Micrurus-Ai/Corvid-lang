# A built server does what comes before an approval once

The built server's half of "an approval step runs once" (proposal
`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`). The shared runtime part
and serve's half are the serve side's (#1250).

## What changed

- The bridge's runtime can be bound once to a held request's record after the route is chosen
  (`BridgeState::bind_held_record`), so every later call of the process (table reads and writes,
  tools, prompts, HTTP) goes through the record as serve's request runtime does.
- New `ffi_bridge/held_record_exports.rs`:
  - The first run of a request a signed-in caller makes to an entry behind `@approval` is bound to
    `HeldRecord::first_run` under a fresh key.
  - Its held row names that key (`hold_with_record`).
  - A request that joined the approval already waiting, or never waited, has its record dropped
    when the process ends.
  - Old records that nothing names are swept when a first run starts. A built server has no
    long-lived process to sweep at start, as serve does.
- An approved step's run (the runner's child) receives the held row's `record_key` in `HeldRun`
  and is bound to `HeldRecord::approved_run`. A run that only checks the held arguments binds
  nothing.
- `GrantSeen` carries `work_changed`, and `onto` passes it to the deciding approver, so
  `approval_decisions::approve` answers `409 work_before_approval_changed` as on serve. A run
  stopped there says what it saw when the process ends, because no `approve` or answer follows
  the stop.

## Tested

- `an_approval_does_what_comes_before_it_once` (4) now runs on both servers (`BUILT_SERVER_HALF =
  true`). It covers:
  - each step's work done once;
  - a restart between the steps;
  - changed work refused with 409;
  - the request that never waits.
- The built server approval suites: the upload, several-approvals, refuse-alike, asked-twice,
  declared-risk, approved-once, requester-reads and approved-page tests, and the program that holds
  none. `cargo check --workspace --all-targets`.

## Not tested

- A server killed during a first run. The sweep covers the record it leaves, by the shared
  `sweep_records` and its own test, but no built-server test kills one.
- A streamed answer behind `@approval` keeping a record.
