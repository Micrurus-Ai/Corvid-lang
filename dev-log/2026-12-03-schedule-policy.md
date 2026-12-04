# 2026-12-03: A schedule declares what happens to a missed run and a failed one

**What shipped (SP-1 of [schedule policy](../docs/proposals/schedule-policy.md); shared grammar, built after one working day without objection).**
- **Grammar:** a `schedule` ends its line with `:` and declares, indented, `missed:` (`skip`, `run once` or `run each, up to N`) and `retries:` (a count, `0` included), each at most once.
  - The words are contextual, so they stay ordinary names elsewhere.
  - `up to 0` is refused, pointing at `missed: skip`.
- **Checker:** a schedule without both is `E0283`, naming each missing line and its values. There is no default, because whether a missed invoice run fires and whether a message is retried are the author's decisions.
- **`corvid schedule run`:** the manifest carries the declared policy instead of the hard-coded `fire_once_on_recovery` and three retries.
- **`corvid upgrade apply`:** writes `missed: run once` and `retries: 3`, the behavior schedules had, into old programs.
  - The block goes after the line's last token, so a trailing comment stays.
  - The file's line endings are kept.
  - Applying it twice changes nothing.
- **Upgraded:** the six example programs with schedules. The jobs guide's example sends an email, so it now declares `missed: skip` and `retries: 0`, and the guide explains both lines.

**Found and fixed: the bounded missed-run policy flooded the queue anyway.**
- `EnqueueAllBounded` enqueued the first `max` missed runs and marked only the last of those as fired, so the next recovery fired the next batch. A long outage still flooded the queue, just a batch at a time.
- Now each schedule carries its own `max_missed` (a new `queue_schedules` column, added to existing queue databases on open). The most recent N missed runs fire, and the older ones are skipped and reported. All of them are marked handled, so nothing missed fires later.
- Test: `run_each_up_to_n_fires_the_most_recent_and_skips_the_rest`, with a restart of the queue in between.

**Refactor first:** schedule parsing moved out of `server_route.rs` into `parser/decl/schedule.rs`, in a commit of its own, before the grammar changed.

**Tests:**
- the parser test `a_schedule_declares_what_happens_to_missed_and_failed_runs`, covering every form and each refusal;
- the checker test `a_schedule_without_its_policy_is_refused_by_name`;
- the upgrade unit test;
- the runtime test above;
- the existing schedule, audit, agent-graph and build tests, with their sources given a policy;
- the grammar drift evidence for `schedule_policy`.

**Next:** SP-2 shows each schedule's policy in the application contract and `corvid graph`.
