# A built program says when Python it imports is missing

## What was wrong

A built program checks its Python as its runtime starts. A program that only calculates starts no runtime, so a program that imported a module and never called it checked nothing: built, it answered; on the interpreter, the same source was refused.

## Decisions

- **A warning now, a refusal on or after 2027-06-30.** The program works today, and the stability promise gives a program that works at least six months and two releases of warning. The date and what replaces the warning are on the backend list.
- **No runtime is started for it.** The check is made where the program's Python calls are installed. "Starts no runtime" is the value that already decides whether `main` starts one, so the two cannot disagree. The compiled call has no new argument: `check_at_start` was 0 or 1, and 2 asks for the warning.
- **The registration stays where it was,** before the build's and the settings' marks. The check reads neither: it takes the Python the `corvid.toml` beside the program declares, by the function the runtime uses.
- **The same check, the same words.** What is missing is found and told by the one start check; only the sentence around it is new.
- **Handing the declared Python to the plugin loader is one function now** (`python_library::hand_over`), called by the runtime and by this check.

## Found on the way

A program that calls its Python, asked only for its check, left a trace of a run that never happened. The check ends the process before its runtime is started, so the end, which removes such a trace, found no runtime. The check now removes the trace itself, whether it passes or refuses.

## What it costs

A program that imports Python and never calls it now loads Python once as it starts. On Windows, with a debug build of the runtime, the median start and end of such a program was 86 ms, and 35 ms for the same program with no import (20 runs of each, taken in turn, 2026-12-31). A program that calls its Python already paid this.

## Tested

On Windows. `parity::python_calls`: a missing module nothing calls is warned about once and the program answers; one that is here is not mentioned; a replay looks for none; and with `CORVID_PYTHON_CHECK=1` no code runs and no trace is left, while the trace of an earlier run, and a file named by `CORVID_TRACE_PATH`, are kept. The trace that was left was seen first, by that test. The runtime's own tests, the driver's Python tests, `verify --corpus` and the launch check pass.

## Not tested

macOS and Linux, before the pull request's own run. A build with a bundled Python that shows the warning: its test is written, and runs in the `python-bundle` CI job, since a bundle is refused on Windows, where this was built.
