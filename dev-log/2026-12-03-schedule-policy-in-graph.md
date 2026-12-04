# 2026-12-03: `corvid graph` shows each schedule's policy

**What shipped (SP-2 of [schedule policy](../docs/proposals/schedule-policy.md), the graph half).**
- **The graph:** `corvid graph` now shows what happens to a schedule's missed runs and how many times a failed run is retried, in the words the source uses:
  - text: `schedule 0 2 * * * UTC -> rollup (missed: run each, up to 7, retries: 2)`;
  - the Mermaid node, on a second line;
  - the JSON document's `schedules[].missed` and `retries`, additive fields left out when absent.
- **One wording:** `corvid_ast::MissedRuns::describe` is the only place a policy is put into words.
- **Why:** an operator, or an assistant reading the graph, can answer "will tonight's run happen if the server was down?" without opening the source.

**Filed:** the application contract has no schedules section, so a page cannot show when a job runs or what an outage does to it. Adding one is shared contract surface, so it is on the roadmap to propose to frontend development first.

**Tests:**
- `a_schedule_is_a_root_naming_the_entry_it_runs` now checks both policies and the JSON field;
- `a_schedule_shows_its_missed_run_and_retry_policy` checks the CLI's text and Mermaid forms.
