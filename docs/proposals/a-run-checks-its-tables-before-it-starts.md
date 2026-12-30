# A run checks its tables before it starts

Readiness item 689. `corvid serve`, the job workers, a built server and a built job runner refuse to start while a table the program declares is not in its database as declared. `corvid run` and `corvid act` did not ask. They opened whatever the database held:

- A column changed from `Option<Genre>` to `String` with no migration. `corvid migrate plan` and `corvid migrate status` refused the change. `corvid run` ran and counted the rows of the table as it was.
- A column was renamed with no migration. `corvid run` stopped at its first read and said `column `category` of table `Book`: the database holds Null where the declaration says String`. The column is not in the database. Had it been declared `Option<String>`, every row would have read `None` and the run would have gone on.

Both were seen on the interpreter and in native code before this change.

## The design

**`corvid run` and `corvid act` make the start check `corvid serve` makes, before any of the program runs, in the same words.**

```text
$ corvid run main.cor
error: `corvid run` did not start: table `Book` of database `library` has no column `category` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

- **One check.** The three questions (is each table and column there; do the migrations hold every declared change; is each stored table as declared) and their words are the runtime's: `TablePresence`, `DeclaredSchemas::start_refusal` and `hand_edit_refusal`. `corvid serve` asked them from a file in `corvid-cli`, which `corvid run`, in `corvid-driver`, could not call. The file moves to `corvid-driver` (`tables_at_start.rs`) unchanged, and every command calls it there. Nothing is written a second time.
- **Before a tier is chosen.** `corvid run` asks after the program compiles and before it decides between native code and the interpreter. So both engines refuse alike by construction, and nothing has been built or run when it refuses.
- **Each command keeps its exit status.** `corvid run` and `corvid act` exit 1, as they do for every other refusal of a run. `corvid serve` and the job workers go on exiting 2 for a start refusal, and a built server 1. The servers disagree with each other; that is left as it is here, because changing a status can break a script and this fix does not need it. It is reported as its own problem.
- **An absent column is called absent.** SQLite answers a read that names a column the table does not have with no error: it reads the quoted name as a piece of text. The runtime took the missing cell for `Null`. It is now the failure `table `Book` has no column `category` yet`, with the migrate commands, for a read and for a write, on SQLite and PostgreSQL. With the start check in place this is met only when a table changes while the program runs, or in a built program started on its own (below).

## The cases

- **A table and no `migrations/` folder: the tutorial's first run.** The tables chapter plans, applies, then runs, and that path is unchanged. A first `corvid run` before migrating already stopped, at the first operation on the missing table, with the two commands. It now stops at the start with the same two commands and the database file it looked for. `corvid serve` already did exactly this.
- **A program that declares a table and a run that never reaches it.** Checked all the same. Which statements a run reaches depends on its input, so a check made only on the path taken would let a program run on Monday and stop, or read wrongly, on Tuesday. `corvid serve` checks every declared table for the same reason. The cost is that a program whose `main` never touches its table must be migrated before it runs. One test in the repository was such a program, and it now migrates first.
- **A program with no table.** Nothing is asked and nothing is opened.
- **An in-memory database** (`location: ":memory:"`). A new one is empty each time, so its tables are missing at every start and it is refused, as any missing table is. No migration can ever have made its tables, so a run that reached one already stopped there, with the same commands.
- **PostgreSQL.** The first and third questions are asked of the live database. The second, replaying the migration files, needs a scratch database, so on PostgreSQL only `corvid migrate plan` asks it, as before. A database that cannot be reached does not stop the run: it is named in a warning, and the first operation on it fails with the database named.
- **`corvid test`.** Not checked, by design: a test never opens the application's database. It has its own, made from the declarations.
- **Where `migrations/` is looked for.** In the directory the command is started in, as `corvid serve` and `corvid migrate` do.

## The cost on each run

For a program with tables: the source is parsed once more to find the tables of imported modules, each SQLite database is opened once and its catalog read (no row is read), and the migration files are replayed into an in-memory SQLite database. On PostgreSQL it is one more connection and a catalog read. The check runs on a runtime of its own that is closed before the program starts, so the interpreter opens the database a second time. Sharing the connection would save that, and would mean the interpreter and native code no longer ask in one place. A project with hundreds of migrations replays all of them on each run, as `corvid serve` does on each start.

Measured once, on 2026-12-28, with debug builds on one Linux machine: `corvid run --target interpreter` on a program with one table and one migration, five runs before the change and five after. Before: 229, 33, 37, 50 and 53 ms (the first with nothing cached). After: 52, 65, 36, 49 and 36 ms. The check does not show against the spread between runs. Not measured: PostgreSQL, a release build, a project with many tables or many migrations.

## Alternatives

- **Check only the tables the run's entry agent can reach.** Smaller refusals, and a second way to decide which tables matter, which the servers would not share. Rejected: one check.
- **Check at the first table operation.** Keeps a run that never reaches a table going. Rejected: by then the program has run, and may have written elsewhere, called a model or sent a request.
- **Warn and run.** Rejected: narrow by refusing, never by degrading. The warning would scroll past and the wrong count would still be printed.
- **Only reword the "holds Null" message.** That fixes the sentence and leaves a program running on a table its declaration no longer describes.

## The three tiers

- **Backend:** a script, a one-off `corvid run` and an action called from the command line stop before they read or write a table that is not as declared.
- **Interface:** nothing new. A form already posts to a server that made this check.
- **AI:** an agent run from the command line, and an assistant's action called with `corvid act`, never act on rows read through the wrong declaration.

## Both engines

`corvid run` asks before it chooses an engine, so the interpreter and native code refuse with the same words and status; one test runs each program with `--target interp` and `--target native` and compares everything said.

**A program built with `corvid build` and started on its own** (the second half, built after this one). A built server and a built job runner carry their tables' declarations and ask at start. The build now writes the program's `checked_tables` and `declared_schemas` into the plain program too, and its `main` calls `corvid_entry_check_tables` before it reads its arguments, which asks `ffi_bridge::start_tables::refusal`, the function the two runners ask. The refusal names the program as it was started, as a job runner's does. A program with no table carries nothing and asks nothing. `corvid run --target native` builds without the check, since `corvid run` has asked already.

## Stability

Read against [what may change](../stability.md).

- **A program that was correct is unaffected.** A program whose database was made by its migrations, and whose declarations match them, starts as before. The servers already make this same comparison at every start, and it is built never to refuse a database its migrations made.
- **What is newly refused** is a run against a database that does not hold what the program declares. The tables reference already said a table is created by a migration and that `corvid run` stops on a table no migration created; it stopped later, or not at all when the difference was a column's type. Behaviour that contradicts the reference is a bug and is fixed. This is the "new refusals" case: it is listed in the release notes.
- **One thing a working program can notice:** a program that declares a table and never touches it in a run started without migrating before, and now does not. It gets its own heading in the release record, with what to run.
- **Exit status.** No command's exit status changes. `corvid run` and `corvid act` exit 1 for the new refusal, as for their others.
- **Checked against the repository's own programs.** Tests that ran a table program with `corvid run` or `corvid act`: two relied on running without a migration (one made its table with SQL by hand, one never read its table) and now migrate first. The nine examples that declare a table are servers; each README plans and applies its migration before anything is started, and their tests do the same. Not run here: the whole test suite, which CI runs on the pull request.

The record is [`docs/releases/next-a-run-checks-its-tables-before-it-starts.md`](../releases/next-a-run-checks-its-tables-before-it-starts.md).

## Slices

One slice: the move, the two call sites, the absent-column words, tests and pages. The plain built program's start check (above) followed as a second slice. Out of scope: sharing the check's connection with the run.
