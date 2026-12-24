# An approved run is charged to its activity

Readiness item 363, found with #1260.

## What was wrong

#1260 gave each entry in a person's activity what its run spent on models. A request that stops at `approve` runs again when a reviewer approves it, and that run was never charged. The entry showed only what the request spent before it stopped. An action whose model call comes after its `approve` read $0.

## What changed

- The runtime's one `approve` (`approval_decisions`) charges the run it releases, once, right after it runs, however it ends: answered, failed, stopped at its next step, or refused as changed. It does this before the entry moves on to a next step.
- The charge goes through one new function, `approval_activity::charge_run`, which finds the call's entry by its approval and adds to it with `ActivityStore::charge`. A built server can call the same function.
- `corvid serve` gives each decision its own usage ledger and runs the approved request with it (`Runtime::with_run_usage`). A call that the run serves from the request's record (#1250) is not added to that ledger, so it is not charged a second time.
- A denied approval runs nothing and charges nothing more.

## Decisions

- **Charged in the shared `approve`, not in each place a run ends.** There are six ways an approved run can end. One call after the run covers them all, and covers new ones.
- **A new `DecisionServer::charge_run` with a default that does nothing.** The built server's side lives in files this change does not touch. A required method would have broken its build. The default is documented as the gap it is, and the readiness list holds the built server to it.

## Tested

- `every_ended_run_is_charged_to_its_activity`: the new test `a_run_an_approval_releases_is_charged_to_its_entry` failed before the fix (the entry whose model call comes after `approve` read $0) and passes after. It also holds that a call before `approve` is charged once, not twice, and that a denied request is charged only its first run.
- The other tests named in the pull request.

## Not tested

- A built server. Its approved run is not charged yet; the pull request says what it needs.
- macOS, and Linux until this change's own CI run.
