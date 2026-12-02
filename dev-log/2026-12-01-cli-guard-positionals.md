# 2026-12-01: The CLI docs guard checks values passed by position

**What was missing.** `cli_reference_doc` checked that each documented `corvid` command and flag exists, but not how values are passed. So `corvid jobs inspect <id>` passed, although the command takes `--job <id>` and refuses a bare value. The dev-log for the guard named this gap.

**What shipped.**
- **The guard reads each command's `Usage:` line.** A documented line that passes a value by position (a `<value>` not right after a flag, or a trailing word such as `grant reviewer`) now needs a command whose usage declares a positional argument. Clap writes those as `<NAME>` or `[NAME]`.
- **The twelve lines it caught are corrected,** in `docs/reference/cli.md` and `docs/guides/jobs.md`:
  - `jobs inspect`, `explain`, `retry`, `cancel`, `export-trace` and `checkpoint list` take `--job <id>`;
  - `jobs dlq` has no `list` or `triage` subcommand.
- **Test:** `cli_reference_doc::the_positional_check_reads_usage_lines` pins the usage reading.
