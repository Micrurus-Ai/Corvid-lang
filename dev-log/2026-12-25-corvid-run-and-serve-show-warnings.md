# `corvid run` and `corvid serve` show warnings

Readiness item 447, found by the change that made `corvid build` show them (item 441).

## What was wrong

`corvid run` and `corvid serve` showed no warnings from the checker. Both compiled through `compile_to_ir_with_config_at_path`, which returns the IR or the errors and drops the warnings, and neither called the renderer `corvid check` and `corvid build` use. A developer who only ran or served a program never learned of W0214, W0103 or any other warning.

## What changed

- **One renderer, where every command reaches it.** `show_warnings` moved from `corvid-cli`'s `commands/misc.rs` to `corvid-driver`'s `render.rs`, beside `render_all_pretty_warnings`, which it calls. `corvid run`'s compile lives in the driver (`run::run_with_target`), which cannot call into the CLI, so the renderer had to move down to be the one copy. `corvid check` and every `corvid build` target now call the driver's.
- **`corvid run`** (`run_with_target`) compiles with `compile_checked_at_path`, the function `corvid check` runs, in place of `compile_to_ir_with_config_at_path`. It shows the warnings once, after the compile that counts (a run that first fetches missing packages compiles twice and shows the second's), then the errors if there are any, then runs. Every target goes through it: auto, `--target=interpreter` and `--target=native`.
- **`corvid serve`** (`cmd_serve`) does the same before anything else starts.

`compile_checked_at_path` and the old path differ in nothing but the warnings: both call `typecheck_with_sources` with no open sources and `lower_driver_file_with_notes` with Python files needed.

## Decisions

- **Stderr only.** A run's stdout is the program's output, which people redirect and scripts read (`scripts/book_runs.py` reads it). The serve's listening line is on stdout and tests read it from there; the warnings do not touch stdout.
- **A warning never stops a run or a serve**: exit codes are as before.
- **Compile once.** Checking first and then compiling would compile every program twice; the run compiles once, through check's own function.
- **No reload.** `corvid serve` compiles once, at start, and says so in its banner. There is no rebuild to show warnings after, so "once per build" is once per start. `corvid dev` serves a static console and does not compile a program to run.

## Found on the way

- Nothing else. The stale sentence in `corvid build`'s learnings entry ("`corvid run` and `corvid serve` still show no warnings") and in `docs/reference/cli.md` was changed here.

## Tested

See the pull request.
