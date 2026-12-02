# 2026-12-02: Where a running program reads its `corvid.toml`

A `corvid.toml` can override a model's price, so where a program reads it decides what calls cost. Each way of running a program now reads exactly one place:

- `corvid run`, `corvid serve` and the other commands read the program's project.
- A compiled binary reads the `corvid.toml` beside it. `corvid build` copies the project's file there.
- `CORVID_CONFIG=<file>` names another file.

Nothing is read from near the directory a program happens to be started in any more. A configuration that is missing (when named) or broken stops the program at start, naming the file.
