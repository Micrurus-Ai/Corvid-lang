# A call through a module that did not load is refused when checked

Market-readiness item 541, found with 519 (#1392).

## What was wrong

Each imported module is checked again on its own, with its imports loaded a second time from its file (`typecheck_imported_modules` in `corvid-driver/src/pipeline/mod.rs`). That second walk's load errors were dropped, on the grounds that the program's walk had already reported them, and `check_imports` then dropped the "unknown alias" error (E0304) of every alias whose module did not load, because a load error explains it (#938). Both drops assumed the two walks fail in the same places. When only the module's own walk failed, nothing was said: a call through the alias was typed as unknown, `corvid check` passed, and the program failed when it ran.

#1392 met one way the walks disagreed (a package's own file resolved its imports as local paths) and fixed it. The other way, reproduced on a build of `main` before this change: the module's own walk found its packages through the `Corvid.lock` nearest the module, while the program's walk loads every module's packages through the program's lock. A project with `lib/Corvid.lock` beside `lib/helpers.cor` (a folder that is also a project of its own, for example), where `helpers.cor` does `import "corvid://@scope/greet/v1.0.0" as g` and only the program's lock locks it:

- `corvid check main.cor`: "ok: main.cor — no errors".
- `corvid run main.cor`: "interpreter does not yet support: bare top-level declaration reference (imports/functions)" at `g.hello()` in `lib/helpers.cor`.

Worse than the refusal: had `lib/Corvid.lock` locked another version of the package, the module would have been checked against that version while the program ran the one the program's lock pins.

## What changed

- **Every module's own walk finds packages through the program's lock**, the one the program's walk loads them by. #1392 did this for a remote module only; a local module took the lock nearest its own file.
- **A load error only the module's own walk met is reported**, in the module's file (`pipeline/unreported_load_errors.rs`). An error the program's walk already reported is not shown twice; a cycle counts as the same cycle whichever of its files the walk started from. With the first change no case is known where the walks disagree, so this is the guard that keeps the E0304 drop honest: if they ever disagree again, the program is refused with the load error, never typed as unknown in silence.

The E0304 drop of #938 is unchanged, so a module that did not load is still one error (the load error), not one more per use of its alias.

## Decisions

- **The program's lock, not the module's.** The program runs what its lock pins, so the check must read the same. A nested lock is the lock of another project; it governs that project when it is built on its own.
- **No new error code.** A load error keeps the code it has (E0330 to E0337); the guard only stops it from being lost.
- **Compare load errors by what they say,** not by a new `PartialEq` on `ModuleLoadError`: two errors are the same when they would read the same to the user, which is what "already reported" means.

## Tested

In WSL, on a target directory shared with other worktrees.

- `cargo test -p corvid-driver --test a_call_through_a_module_that_did_not_load`: 2 passed. `a_module_with_a_lock_of_its_own_is_checked_against_the_package_the_program_loads` failed before the change ("the program runs: ... bare top-level declaration reference") and passes after, on the interpreter and as a built binary (both print 14). `a_module_whose_package_did_not_load_is_one_error_naming_the_package` (a package no lock has) holds that the load error is the one error, with no E0304 beside it; it passed before and after.
- Unit tests in `pipeline/unreported_load_errors.rs`: an error only the module met is shown in the module; one already reported is not shown again; a cycle met from another of its files is the same cycle.
- See the pull request for the full list of result lines.

## Not tested

- The full workspace suite, macOS and Windows: CI runs them.
- The guard against an unknown future disagreement between the walks is tested by its unit tests only, since no program is known that reaches it after the first change.
