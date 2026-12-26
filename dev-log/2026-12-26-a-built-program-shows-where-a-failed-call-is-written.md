# A built program shows where a failed call is written

**What.** When a tool, connector or MCP call fails and nothing catches it, a program built with `corvid build` now prints what `corvid run` prints: `error:` with what failed, then the file, line and column, the line itself and a mark under the call. A failed prompt call does the same. Before, it printed only ``corvid: `fetch`: ...`` or ``corvid: prompt `summarize`: ...``. These are the first two slices of [the proposal](../docs/proposals/a-built-program-shows-where-a-call-failed.md). Streamed prompts, table calls and atomic blocks are the next ones, listed there.

**How.**

- `corvid_ast::place_lines` is the one rule that draws the lines, lifted unchanged from `corvid run`'s error rendering.
- The driver keeps the text each file was compiled from in `IrFile::sources`, each named by its way from the project (`config_loader::shown_path`). `ProgramSources::place_of` picks the file of the agent a span belongs to.
- `corvid run` draws a run error from those sources. Code generation draws the place of each runtime call with the same function and embeds it as text. `corvid_runtime_call` takes it as two more arguments.
- `corvid_prompt_call_typed` takes the place the same way, and every failure in it goes through one wrapper.
- The runtime's `outage::shown_at` is the one rule that turns the native line into the interpreter's. It prints `error:`, what failed (the line without the ``corvid: `fetch`: `` or ``corvid: prompt `summarize`: `` it opens with), and the place. It uses the lines only when the failure ends the program. A failure a library's host or a `show_each` row holds keeps its old words, which those readers have always had.
- `IrFile` has no serde, `Hash` or identity implementation, and `sources` joins none, so nothing that compares or caches programs sees it.

**Decided.**

- The path is project-relative, never absolute. A built binary may be sent to someone else, and it must not carry the build machine's directories. A file outside the project is shown by its name alone.
- The line shown is the author's own source text, embedded in the binary. Anyone who can read the binary could already read the strings in it, but a source line can hold a literal the author did not mean to ship. The proposal says so.
- An agent the compiler made (`__corvid_*`) gets no place, as it gets no line for an arithmetic error. Its spans belong to another agent.

**Found and fixed on the way.** `corvid run src/main.cor` gave the project directory as an empty path, because the source path's ancestors end at `""`. An empty path is a prefix of every file, so every file looked inside the project and was shown by its whole path, with a doubled `/`. The path is now made whole first. Held by `config_loader::tests::a_file_is_shown_from_its_project_never_from_the_machine`.

**Found and filed.** A connector declared in an imported module does not run on either engine (readiness 366).

**Tested.**

- `a_failed_call_is_shown_where_it_is_written_on_both_engines` runs one refused connector call on both engines. It compares their stderr line for line, checks it against the expected lines, and checks that neither names the project's directory. Before the change, the native run printed ``corvid: `fetch`: tool `http` failed: ...``, seen by hand.
- `a_failed_prompt_is_shown_where_it_is_written_on_both_engines` does the same for a prompt with no model named.
- `a_stop_is_shown_at_its_call_in_the_interpreters_words`, a unit test of `shown_at`.
- The driver's prompt suites (7 files), parity `prompt` (10), and the CLI recorded-answer and fallback tests.
- `a_refused_request_is_reported_in_the_same_lines_on_both_engines` (from #1417, ignored until this change) is un-ignored and passes: each refused case of a URL known at run time prints the same lines on both engines.
- Runtime lib: 1097 tests.
- Codegen lib: 78.
- Driver lib: 329, including the run-error and shown-path tests.
- IR lib: 53.
- Parity `outages`: 24.
- The driver's connector and native tool suites: 13 files.
- `build_server`: 5. `native_routes`: 29.

**Not tested.**

- A failing call inside an imported module, end to end. Importing std needs its files copied into the project, and a module's connector does not run (366). The module rule is the same function on both engines, and `run_error`'s unit test holds it.
- A streamed prompt's failure, and a citation check's. They still print their old line natively until their slice lands.
