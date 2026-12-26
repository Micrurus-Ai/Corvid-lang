# A run that returned an error says so

Readiness item 615. The run half of `docs/proposals/a-returned-error-is-not-a-failure.md` ("Narrowed, and what comes next"), on top of item 611 (#1423), which made the person's record of the call say `returned`.

## What changed

- `corvid-runtime/src/run_progress.rs`: `RunState::Returned`. `RunState::word(self) -> &'static str` is the one place a run state's word is written; `RunState` now serializes through it (it derived `rename_all = "snake_case"`), and `RunState::ended_from_word(&str) -> Option<RunState>` reads a stored word back. The built server's run module calls `word` rather than writing `"returned"` itself.
- `corvid serve`, `serve_cmd/action_runs.rs`: `ended_state` decides `Returned` with `reply::returned_an_error`, the same test the reply's status and the person's record use. It tested `Value::ResultErr` directly, so an `Err` carrying a grounded mark ended `succeeded`; that is fixed with it.
- `serve_cmd/durable_runs.rs`: a durable run's end is stored and read as a `RunState`, in its word. It mapped every state but `succeeded` to `failed` when storing, and every unknown word to `failed` when reading. Stored words are now read exactly (`ended_from_word`); an old `failed` stays `failed`; a word no release wrote still reads `failed`, as before.
- `act_run.rs`: `corvid act --server` stops following on every ended state, read by `ended_from_word` (`has_ended`), so `returned` is never waited on forever. It exits 1 on `returned`, with a comment saying why.
- `page_scripts/action-progress.js`: `returned` is an ended state. `scripts/check_fan_out_progress.mjs` holds it: its declared-error fixture now ends `returned` with `422`.
- Docs: `docs/reference/action-runs.md` drops the "not built yet" sentence #1423 added and documents `returned`; `docs/reference/cli.md` says `corvid act` exits 1 unless the run `succeeded`; #1423's release note is extended; the proposal records that the slice is built.

## Decisions

- **One word function, in the runtime.** Both servers fill a run's state from `RunState::word`, so the built server's template carries no copy of the string. `Serialize` goes through it too, so a snapshot and a stored record cannot drift.
- **`corvid act` exits 1 on `returned`.** It is not a failure, but the action did not do what was asked; a shell script that chains on the command must not go on as if it had. The printed line names the state, so a reader tells the two apart.
- **A returned error whose person asked to cancel still ends `cancelled`.** Both servers end a run cancelled when its person asked and it did not succeed first; `returned` is not a success, so that rule is unchanged.
- **The page's run status says "Not done", as the activity panel does.** "Not done: Not found." names a choice's variant in the panel's words; a reply that names no case reads "Not done (HTTP 422).". "Action returned" was not plain to a person and disagreed with the panel. The two scripts are served as separate files with no shared module, so `humanize` is copied into `action-progress.js`, and `page_scripts::tests::a_run_and_its_record_name_a_returned_case_in_the_same_words` holds the copies equal.

## Two halves

The built server's half (`corvid-driver/src/build/run_receipts_template.rs`: end a run whose `out.returned_error` is set `returned`, before the `status >= 400` → `failed` arm, through `RunState::Returned.word()`) is the native session's commit on this same branch. Until it lands, `a_run_receipt_is_given_alike_on_both_servers` fails: `corvid serve` says `returned` and the built server `failed`. The test is not weakened; it now also asserts `corvid serve`'s `returned` by name.

## Tested

- `corvid-cli --test a_run_that_returned_an_error_says_so` (new, `corvid serve`): a run whose action returns `Err(Missing(0))` ends `returned` at `GET /runs/<run>` with its `422` reply; a fault (`10 / 0`) still `failed` with `500`; a success `succeeded`; the person's records say the same three words. It failed with `ended_state` giving `Failed` for the returned error, and passes now.
- `corvid-runtime` `run_progress::tests::a_run_state_is_read_and_written_in_one_set_of_words` (new): every state's word, its serialized form and its read-back agree. `activity` test extended: the record's `returned` is `RunState::Returned.word()`.
- `corvid-cli` `durable_runs::tests::a_durable_runs_end_reads_back_as_it_was_stored` (new): each ended state is stored in its word and read back; an older record's `failed` for a returned error reads `failed`.
- `corvid-cli` `act_run` tests: `has_ended` stops on `returned` (new); `print_result` exits 1 on `returned`.
- `scripts/check_fan_out_progress.mjs` with node: the `returned` fixture ends the page's progress; it hung and failed with the old ended-state list.
- `serve_action_runs`, `serve_durable_runs`, `serve_activity` still pass.

Not run here: `a_run_receipt_is_given_alike_on_both_servers` and `a_returned_error_is_recorded_apart_from_a_failure` build a native server; CI runs them. The first is expected to fail until the native half lands. `scripts/verify_fan_out_progress.py` (a browser) was not run; its failure case is a fault, so its `failed` holds. A returned `Err` carrying a grounded mark now ends `returned` (it ended `succeeded`); no test builds such a value through a run.
