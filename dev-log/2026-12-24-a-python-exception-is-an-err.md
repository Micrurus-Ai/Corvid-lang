# A Python exception is an `Err`

[Proposal](../docs/proposals/a-python-exception-is-an-err.md). Item 506.

## What it is

An `import python` function declared to return `Result<T, String>` gives its value as `Ok` and an exception it raises as `Err("ValueError: ...")`. It stopped the run before, and the guide said otherwise.

## Decisions

- **The plugin says whether the function itself raised**, so a missing module is never taken for an answer. The boundary between `corvid` and its Python plugin is version 3; an older plugin is refused by name.
- **The runtime makes the `Result`**, before the call is recorded. Replay, a held request's record and a circuit breaker then see an ordinary `Result`.
- **A plain value becomes `Ok`.** An ordinary Python function did not fit a declared `Result` before: it had to answer as `{"ok": ...}` itself. That form still works: the runtime asks the public JSON decoder what a `Result` looks like. The first version of this change knew only the exact form with a `tag`, and broke the others; the review of its pull request found it.
- **A plugin of another version is refused with the command that replaces it**: the installer, `cargo build -p corvid-python`, or removing `CORVID_PYTHON_PLUGIN`, by where the plugin came from. The refusal said only "install them together".

## Tested

- `a_python_plugin_of_another_version_is_refused`: a real library that speaks version 2, found beside an installed `corvid`, in a cargo build, and through the setting.
- `a_python_exception_is_an_err`, three tests: `corvid run`, `corvid serve` and replay with the file gone; the faults that still stop the run; a secret in an exception.
- The tests of `corvid-runtime` and `corvid-vm`, and the other tests that call Python.

## Not tested

- macOS, and Linux until this change's own CI run.
- An `async def` function: direct imports use synchronous functions.
