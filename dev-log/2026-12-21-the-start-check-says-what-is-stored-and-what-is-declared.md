# The start check says what is stored and what is declared

Readiness item 255, found while building the PostgreSQL half of the start check.

**What was wrong.** The start check, which refuses a database changed by hand, said each difference in the planner's words. Those words describe the migration that would undo the difference. A column whose `NOT NULL` was dropped by hand was refused with "change `text` from an optional `String` to `String`; the migration fails, changing nothing, while any row has no value". A missing index read "index (owner, id) for the queries in …", and a type changed by hand read "changes from `Int` to `String`, which does not convert every stored value exactly". A reader of a start refusal wants what differs, not a migration they are not about to run.

**What.** Each thing the planner finds now carries a second wording, stored against declared. It is written in the same place as the planner's own, from the same values, so the two cannot disagree about what differs:

- `TableChange::differences`, beside `summary`, for each rename, addition, retirement and changed column.
- `PlanRefusal::stored`, beside `difference` and `fix`, for each refused change.
- `IndexChange::difference`, beside its `comment` and `statement`. `plan_index_changes` now returns `IndexChange`s, not `(comment, statement)` pairs.
- `difference_lines` takes `Worded::AsPlanned` or `Worded::AsStored`, renamed from `Refused::WithFix` and `DifferenceOnly`, and picks the wording for every kind of line, created tables and embedding records included.

The start check now says, for example, "table `Note`: column `text` is stored as an optional `String`; the program declares `String`". `corvid migrate plan` and the migrations-check refusal print what they printed.

**Decided.** The second wording is built beside the first, never derived by comparing again. A second comparison could drift from the planner's: say "nothing differs" where the planner refuses, or the reverse. Rule 7 forbids that copy.

**Tested.**

- `migration::tests::each_change_is_also_worded_as_stored_against_declared` and `a_refused_change_is_also_worded_as_stored_against_declared`.
- `built_server_tables::both_servers_refuse_a_database_changed_by_hand_in_the_same_words` (SQLite) and `both_servers_refuse_a_postgres_database_changed_by_hand_in_the_same_words` now hold the exact stored-against-declared sentence, the same from `corvid serve` and the built server.
- Unchanged and passing: corvid-cli `tables_migrate` (PostgreSQL included), `migrate`, `migrate_in_a_project`, `migrate_says_what_it_did`, `serve_missing_tables` and `worker_tables`; corvid-driver `a_database_its_migrations_built_is_as_declared` and `native_job_runner_tables`; corvid-runtime `--lib tables`.

**Not tested.** The stored wording of an embedding column's recorded model. It reuses the record planner's own reason, which already says what is recorded against what is declared, but no test reads it at start.
