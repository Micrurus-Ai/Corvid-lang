# `corvid migrate down` says one line unless asked

Readiness item 246. `corvid migrate status` and `up` print one sentence, and their `name: value` fields only with `--details` ([the rule](../docs/proposals/migrate-says-one-line-unless-asked.md), #574). `down` got its sentence in #945 but still printed every field after it, and took no `--details`. The rule's own proposal said `down` would follow it once it had a sentence.

**What changed.** `down` takes `--details`. Without it, `down` prints its sentence and nothing else: `rolled back 001_ticket.sql on desk.sqlite`, `nothing to roll back on desk.sqlite`, `would roll back ... A dry run changes nothing`, `cannot roll back ... Add the reviewed rollback SQL at ...`, `could not finish the rollback ...`, `saved the history of the previous rollback on ...`. When the files and the history disagree, each disagreement still follows on a `drift:` line, as for `up`, since the sentence only says that they disagree. With `--details`, everything printed before still prints, unchanged in name and order.

The choice is made once, in the shared `Outcome::rollback` and `Rollback` that SQLite and PostgreSQL both use; each engine's `details` closure prints only the drift lines when the fields are not asked for.

## For the release notes

Under what a script sees: `corvid migrate down` prints one sentence; a script that reads its `rollback:`, `state_updated:` or `mutation_intent:` fields adds `--details`, as it already does for `status` and `up`.

## Tested

- Seen failing first, with the source change reverted: `rollback_says_one_sentence_unless_details_are_asked_for` (new; the fields followed the sentence) and `rollback_reports_the_result_before_its_fields` (`--details` did not exist).
- After: `corvid-cli`'s `rollback_report` and `migrate` (14, the `migrate` tests now passing `--details` where they read fields), and every `corvid-cli` test whose name holds `migrat`, `command_help` or `reference` (44).

## Not tested

- PostgreSQL: the same shared code, but not run against a server here (`CORVID_TEST_POSTGRES_URL` not set).
