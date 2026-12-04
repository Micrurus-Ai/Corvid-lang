# 2026-12-02: A compiled binary records its runs where its program says

**What shipped (lineage L5, [proposal](../docs/proposals/lineage-from-runs.md)).**
- **Before:** a compiled binary wrote every run to `target/trace` under the directory it was started in, whatever the program declared.
- **Now:** a binary or library registers its program's `traces:` declaration with the runtime before the runtime starts, as model declarations are. The IR now keeps the declaration (`IrFile::traces`).
- **The rule:**
  - `traces: none`, or no declaration, records nothing.
  - A `traces:` block records under its location, after deleting traces past `keep:`.
  - A location that cannot be opened stops the program, naming it, as `corvid serve` does.
- **Kept:**
  - `CORVID_TRACE_DISABLE=1` and `CORVID_TRACE_PATH` stay as operator overrides; the replay, differential and shadow tools set the latter.
  - `corvid run` keeps recording under the project's `target/trace`, by setting `CORVID_TRACE_PATH` for the binary it runs.
- **Refactor first, in its own commit:** the trace directory (resolve the location, keep it private, sweep old traces) moved unchanged from `corvid serve` into `corvid_runtime::trace_directory`, which both now use.
- **Tests:**
  - native: a block records one run under its location and nothing in the working directory; no declaration and `traces: none` record nothing; an unset location variable stops the binary by name;
  - runtime: the declaration round-trips and decides the tracer;
  - the CLI's lineage, offline and serve smoke tests pass unchanged.

**Decision.** No declaration records nothing. The alternative, keeping the old `target/trace` default when nothing is declared, would write what people send into a directory nobody chose: a privacy choice made by silence, which the laws refuse.
