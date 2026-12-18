# The reader pages name no internal task

2026-12-17. Follows "The reference pages name no internal task" (#844), whose "Found, not fixed here" section this closes.

## What was done

`crates/corvid-cli/tests/messages_name_no_internal_tasks.rs` read three generated reference pages. It now walks every Markdown page under `docs/reference/`, `docs/guides/` and `docs/book/`, plus `README.md`, and holds each line to the same rule as a message. Its comment says which pages are written from source (errors, core semantics, the function reference) and why the project's own records are left out: they are histories of the work, read by the people who do it, and a task's name is how they find it.

Run before the page edits, the widened check failed on 187 lines in 43 pages. All are rewritten in plain words that say what is true today:

- `invention-catalog.md`: 33 "Roadmap:" lines that linked a phase or slice to `ROADMAP.md`, which names no phases, are dropped (each was finished work, and its entry keeps its spec, tour and proof). Five lines naming backend work by code now name it as the backend and AI roadmap does. The partial-streams non-scope said `Partial<T>` would stream "until slice 46d wires provider token streaming"; that slice shipped, and the reason the fields still arrive together is that a `Partial<T>` is read from the whole reply (`corvid-vm/src/interp/prompt/model_json.rs`), so it now says that.
- `inventions.md`: 35 proof-matrix statuses ("Shipped (51a-51c)", "Shipped (B47 G1, G2, G3a to G3c, G4)") are "Shipped"; the per-entry statuses give the date. Not every one was refused by the check (`51a`, `N1 to N6` have no refused shape), but leaving half a column coded would read oddly.
- `grammar.md`: 37 comment edits, no rule changed. Six more code-only names the check does not refuse (`(46b)`, `(45b)`, `B6b`) were in the same comments and went with them.
- The standard library pages, the guides and the book: phases and codes replaced by dates, by "not built yet", or by nothing.

## Found and made stronger

Reading the lines to rewrite them showed several were no longer true, so they say what is true now:

- `decimal.md` said a `Decimal` table column "waits for B09 to map its storage", and `cryptography.md` that a `Bytes` column "is a compile error until B09 maps its storage". Both column types work (`tables_exact_columns.rs`, `tables_binary_columns.rs`).
- `tables.md` "Not yet" said programs that use tables run on the interpreter. A built program reads and writes a table's row since #809; the section now gives the same limits as [what works today](../docs/reference/what-works-today.md).
- `inventions.md`'s tables row listed unique constraints as later work (`tables_unique_columns.rs` exists) and said "the interpreter only"; its shared-actions row said revocation waits "until B11-4" and `corvid act --server` is "B11-5", both done 2026-12-03.
- `docs/book/05-types.md` showed `unwrap_or` as planned syntax landing "in slice 45l". `Option.unwrap_or` and `Option.is_some` exist (`docs/reference/functions.md`), so the block is now compiled code.
- The JSON and SQLite pages quoted native refusals that no longer exist ("interpreter-only in 33R5b; cdylib bridging lands in a follow-up slice"). They now quote what `corvid-codegen-cl` says today.

## Not changed

`docs/reference/functions.md` had no refused line, so no comment in `std/*.cor` needed a change; `scripts/update_function_reference.py --check` confirms the page is current.

The check does not refuse every task-shaped name: `(46b)`, `51a`, `N4`, `G3a`, `E4c-2` have shapes too close to ordinary text (a version, a size, a grid cell) to refuse without false alarms. The pages were read by eye for these where they sat next to a refused line.

## Tested

See the pull request for the exact commands.
