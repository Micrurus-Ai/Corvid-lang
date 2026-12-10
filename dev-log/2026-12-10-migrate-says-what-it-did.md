### `corvid migrate up` and `status` say what they did

**Why.** The dry run of the outsider brief (market readiness item 61). After applying a migration, `corvid migrate up` printed `applied_count: 0`, `pending_count: 1` and `status:pending`. The fields were printed before the migration was applied, so they described the database as it had been. A newcomer could not tell whether anything happened. An operator archiving the output had a record that said the opposite of the truth.

**What changed.**
- `up` applies first and reports after, on SQLite and Postgres. The fields are the history as the command left it: `applied_count: 1`, `pending_count: 0`, `status:applied`.
- The first line is a sentence: what was applied and to which database, what a dry run would apply, what is still to apply and the command that applies it, that the database is up to date, that there are no migration files, or that drift stopped the command.
- One type, `Outcome`, holds what was found before anything changed and writes the sentence and the fields for both engines. The two engines had each printed the fields themselves.
- `mutation_intent` still says `apply_pending` when the command applied something. It is read from what was pending at the start.

**Decisions.**
- *The sentence is first, the fields stay.* Scripts in this repository read `pending_count: 0` and `drift_count: 0` from `status`. No field was renamed or removed.
- *A failed migration now prints only the error.* The fields used to be printed before the failure. The error names the migration, and nothing was changed, so the earlier report was noise.
- *`down` is not changed.* It prints its fields as it goes, so a first sentence needs it restructured. Filed as 61a.
- Three tiers: this is a command-line report and touches no UI or assistant surface.

**Proof.** `migrate_says_what_it_did` runs the real `corvid` through: no files, status with one pending, a dry run, an apply (first line and the fields after), a second apply of two, up to date for `up` and `status`, and drift. The existing `migrate`, `tables_migrate`, `migrate_in_a_project` and `migrate_rekey` tests pass.

**Not tested here.** The new test was not run against the old code; the dry-run notes record the old output. The Postgres path shares `Outcome` and is run by `tables_migrate` only in CI, which checks it still works but not its first line.
