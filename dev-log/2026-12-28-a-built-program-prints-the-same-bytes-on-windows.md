# A built program prints the same bytes on Windows

Issue #1537. The nightly `windows-command-line` run failed on 2026-12-25, 26 and 27 (runs 51778845213, 51938257122, 52099869608) after passing on the 24th (51576630824, at `e5aebdf8f`). Four tests failed on the 25th, six on the 26th and nine on the 27th.

**What failed, and why.** Eight of the nine compare what a built program prints with what the interpreter prints, byte for byte, and differed only in line endings:

| Test | File | What differed |
| --- | --- | --- |
| `a_function_calling_prompt_runs_alike_on_both_engines` | `a_function_calling_prompt_runs_alike_on_both_engines.rs:113` | interpreter `There are 6 mugs.\n`, built `…\r\n` |
| `a_function_held_in_a_local_runs_alike_on_both_engines` | same file, `:147` | the same |
| `a_repair_retry_continues_the_conversation_on_both_engines` | same file, `:219` | the same |
| `a_generated_mcp_module_answers_alike_on_the_interpreter_and_built` | `a_generated_mcp_module_runs_alike_on_both_tiers.rs:70` | a JSON text of five lines: built `\r\n` on each, interpreter `\n` |
| `a_program_that_fans_a_stream_out_builds_and_answers_as_it_runs` | `a_program_that_fans_a_stream_out_builds.rs:58` | built `13 2 4 1243\r\n`, interpreter `…\n` |
| `a_row_that_cannot_be_shown_is_marked_alike_on_both_engines` | its own file, `:116` | a page: interpreter `…</html>\n`, built `…\r\n` |
| `a_trusted_mcp_tool_answers_alike_on_run_and_serve_and_an_untrusted_one_asks_a_reviewer` | `a_served_action_reaches_its_mcp_servers.rs:147` | `corvid run` (native code) printed the JSON text with `\r\n` inside it; `corvid serve` answered it with `\n` |
| `corvid_run_reads_the_projects_file_on_both_tiers` | `config_location.rs:103` | the same JSON text, `--target native` against `--target interpreter` |

In each the product was wrong, not the test. The native runtime's print helpers (`corvid_print_string`, `corvid_print_i64`, `corvid_print_bool` in `crates/corvid-runtime/runtime/entry.c`) write through the C library's `stdout`, which Windows opens in text mode: every `\n` is written as `\r\n`, including those inside the program's own text. The interpreter is Rust and writes the bytes it is given. So a built program on Windows has printed different bytes from the interpreter for as long as it has printed anything. No commit between the 24th and the 25th caused it. What changed is that tests which compare the two engines' raw output were added from the 24th on (#1286, #1301, #1318, #1376, #1414, #1416, and #1274's comparison of `corvid run` with `corvid serve`); the older tests of this kind trim the output, look for a word in it, or, in `crates/corvid-driver/tests/support/printed_text.rs`, replace `\r\n` with `\n` on Windows before comparing.

The ninth, `each_job_runs_the_agent_it_names_on_the_interpreter`, was the test's own: the schedule's last fire could still be waiting when the run's time ended. #1506 fixed it on the 27th, after that night's run began from `a8b053c4d`.

**The decision.** What should a Corvid program write for a line ending on Windows? Two choices: `\n`, the bytes the program gave, on both engines; or `\r\n` on both, by making the interpreter translate as the C library does. `\n` wins. A program's text is its own: a `String` holding a page, a JSON text or a CSV row is not that text once a byte is added to each line, and a built server's answer already carries `\n`. The interpreter has always written `\n` on Windows, Linux and macOS write `\n`, and a Windows terminal shows `\n` as a new line. A program that wants `\r\n` writes it. No reference page said otherwise (the documentation was searched for "CRLF", "line ending" and "carriage").

**What changed.** `corvid_init` in `entry.c`, the first call of every generated `main`, puts `stdout` and `stderr` in binary mode on Windows (`_setmode(_fileno(...), _O_BINARY)`, inside `#ifdef _WIN32`). Standard error is included because the same runtime's C half writes lines there (`CORVID_DEBUG_ALLOC`, out-of-memory messages) while its Rust half writes `\n`. Nothing else in the runtime, the code generator or the workflow changed. A built library (`--target=cdylib`) has no generated `main` and does not call `corvid_init`; it prints nothing through these helpers, and its host's standard streams are the host's to set.

This is a change to what a built program writes on Windows, so under [what may change](../docs/stability.md) it is a change of meaning: it has its own heading, old beside new, in `docs/releases/next-a-built-program-prints-the-same-bytes-on-windows.md`. It comes with no warning in an earlier release: the compiler cannot see who reads a program's output, and the change makes the two engines agree.

**The test.** `crates/corvid-cli/tests/a_built_program_prints_the_bytes_the_interpreter_prints.rs` runs a program whose text has line endings of its own, and one that returns a number, on the interpreter, as a built program and under `corvid run --target native`, and compares the bytes; a second test holds that the built program's standard error carries no carriage return. On Windows both fail before the change, as the eight above did.

**Found and not changed.**

- `crates/corvid-driver/tests/support/printed_text.rs` replaces `\r\n` with `\n` on Windows before comparing a built program's output. With this change it has nothing to replace, and it would hide the fault if it came back. No gate runs `corvid-driver`'s tests on Windows, so removing it here could not be checked; it is reported for the session that owns it.
- The nightly run was red for three days and nobody was told: it runs on a schedule only, and a failed scheduled run notifies nobody who is reading pull requests. Reported with a proposed change, not built here.
