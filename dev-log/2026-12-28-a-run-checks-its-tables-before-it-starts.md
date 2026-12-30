# A run checks its tables before it starts

Readiness item 689, issue #1557. An AI tester changed a column from `Option<Genre>` to `String` with no migration: `corvid migrate plan` and `status` refused the change, and `corvid run` ran and counted the old table's rows. After a column was renamed, `corvid run` said the column "holds Null", though it was not in the database.

**Reproduced,** before any change, with a `corvid` built from `main` that morning (0.2.7-beta.2), on SQLite. One book stored, then the declaration changed:

| Change, not migrated | `corvid run --target interpreter` | `corvid run --target native`, and `corvid build` then the binary | `corvid act` | `corvid test` |
| --- | --- | --- | --- | --- |
| `kind: Option<Genre>` becomes `kind: String` | prints `1`, exit 0 | prints `1`, exit 0 | prints `1`, exit 0 | passes |
| `kind` becomes `category: String`, read with `Book.get(1)` | `column `category` of table `Book`: the database holds Null where the declaration says String`, exit 1 | the same sentence after ``corvid: `table:Book.get`:``, exit 1 | the same sentence, exit 1 | passes |
| `note: Option<String>` added, read with `Book.get(1)` | reads `None`: prints `Dune / no note`, exit 0 | not run | not run | not run |
| no migration at all | stops at the first operation, with the migrate commands, exit 1 | the same | not run | passes |

The third row was not in the report and is the worst of them: a column that is not there read as an empty one, and the run went on. `corvid serve` was run on the renamed column and refused it at start, with exit 2; its tests hold the other rows. `corvid jobs run` and `corvid schedule run` already called the check (read in the code; `corvid jobs run` was run after the change, `corvid schedule run` was not). `corvid test` opens a database of its own and is right to pass.

**The causes.** Two.

- *Nothing asked.* The start check was called from `corvid-cli`'s `missing_tables.rs`, by `corvid serve` and the job workers. `corvid run` is in `corvid-driver` and could not call it; `corvid act` could and did not.
- *SQLite does not refuse a column that is not there.* It reads a double-quoted name it cannot find as a piece of text, so `SELECT "id", "category" FROM "Book"` answers with a cell named `"category"`, quotes and all, holding the text `category`. The runtime looked the cell up by the column's name, did not find it, and took `Null` (`ordered_row`).

**What changed.**

- `crates/corvid-cli/src/missing_tables.rs` moved to `crates/corvid-driver/src/tables_at_start.rs`, in a commit of its own with no change in behaviour. `refusal_before_a_run` asks the same three questions on a runtime of its own. `corvid run` calls it after the program compiles and before it chooses an engine (`run_program`); `corvid act` calls it before it builds its runtime. Both print the refusal after `error: ` and exit 1.
- No exit status changed. A first version of this change made every start refusal exit 1; the coordinator took that out, since a changed status can break a script and the fix does not need it. `corvid serve` and the job workers still exit 2 where a built server exits 1, which is reported as its own problem.
- `ordered_row` answers an error for a column the result does not carry: `table `Book` has no column `category` yet`, with the migrate commands. `named` words the engines' own refusals of an absent column the same way (SQLite's `no such column:` and `has no column named`, PostgreSQL's `column ... does not exist`), through `missing_column`, which the start check already used.

**Decisions.** They are argued in [the proposal](../docs/proposals/a-run-checks-its-tables-before-it-starts.md); in short:

- *Ask before the engine is chosen.* The other place was each engine's own start: the interpreter's runtime and the built program's entry. Asking once, in `run_program`, makes the two refuse alike without a second call site, and refuses before a native binary is built.
- *Every declared table, not the ones this run reaches.* What a run reaches depends on its input.
- *A runtime of its own for the questions.* It costs the interpreter a second opening of the database. Sharing the run's connection would mean two call sites, one per engine.
- *A key made `numbered` with no migration is refused at the start.* `a_key_the_table_numbers.rs` held the words of the first `Card.add` on such a table, and CI caught it in the PostgreSQL job, which was not run here. The start refusal is the right answer: it names the table and the key and says to declare a new numbered table, then plan. The test holds that sentence; the operation's own words stay held by `corvid-driver`'s `a_numbered_key_on_every_engine`.

**Found on the way.**

- A plain program built with `corvid build` and started on its own carries no table declarations, so it cannot make the check. It is the open half of this item. It needs `corvid_codegen_cl::build_native_to_disk` to take the program's `checked_tables` and `declared_schemas`, as the job runner's and route runner's builds do, write them into the object, and call `ffi_bridge::start_tables::refusal` before the entry agent runs. That is the native session's code; it is reported to it, not started here.
- The warning for a database that cannot be asked says "requests that use it fail until it can be reached", which is a server's word in a run's mouth. Reported.
- `corvid eval` runs a program's code on the application's database with no start check and no database of its own. Reported.
- Two known differences between the engines are gone. `examples/project_board/src/main.cor` and `examples/reading_list/src/extract.cor` run unmigrated in the both-engines check, and each engine stopped at its first table operation in its own words. Both now refuse at the start in one sentence, so the two lines leave `tests/both_engines/known_differences.txt` for `no_answer.txt`.
- Two tests ran a table program unmigrated and now migrate first: `lineage_from_runs.rs` made its table with SQL by hand, and `a_rule_is_asked_alike_on_both_engines.rs` declares a table it never reads.

**The proof.** `crates/corvid-cli/tests/a_run_checks_its_tables_before_it_starts.rs`, four tests, each running the real `corvid` with `--target interp` and `--target native` and comparing status, output and error whole; the two refusals are also compared with `corvid serve`'s sentence, and `corvid act` and `corvid test` are run on the same project. Seen failing first, on a build without the two call sites: 3 failed, 1 passed (the program with no table), each because the run printed its answer and exited 0. In `corvid-runtime`, three unit tests for the absent column's words.

**What ran,** in WSL on Linux, after the change: `a_run_checks_its_tables_before_it_starts` 4 passed; `a_rule_is_asked_alike_on_both_engines` 1 passed; `lineage_from_runs` 3 passed; `migrate_in_a_project` 3 passed; `releases_read_what_earlier_ones_wrote` 3 passed (each earlier release's database and migrations still start); `serve_missing_tables` 8 passed; `a_test_has_a_database_of_its_own` 5 passed; `corvid-runtime`'s `tables::` unit tests 95 passed, 1 ignored, the three for an absent column among them. `scripts/both_engines.py`, on the two examples above, the tables chapter's program and the types chapter's three: the lists hold, and each book program agrees on both engines. `cargo check --workspace --tests` finished with no error. The reproduction above was run again with the new build: each run and each `corvid act` refuses at the start with exit 1, `corvid serve` and `corvid jobs run` refuse in the same words, with exit 2 as before, and the plain built program started on its own still prints `1` on the changed column and now says `table `Book` has no column `category` yet` on the renamed one.

**What did not run here:** the rest of the test suite, which CI runs on the pull request with the `full-ci` label; `scripts/both_engines.py` and `scripts/book_runs.py` over every program (the machine had 5 GB of disk free); the built-server and job-runner tests (`built_server_tables.rs`, `worker_tables.rs`), whose exit status after a refusal this change touches for `corvid serve` and the workers; PostgreSQL; Windows and macOS. The cost of the check was timed once, on five runs of a one-table program (in the proposal), and on nothing larger.
