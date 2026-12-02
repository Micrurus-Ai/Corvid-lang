# 2026-12-01: The CLI reference and the jobs guide name only commands that exist

**What was wrong.** Nineteen `corvid` lines in `docs/reference/cli.md` and `docs/guides/jobs.md` named commands or flags that do not exist:
- **Commands:** `corvid init`, `corvid examples list`, `corvid self update`, `corvid self uninstall`, `corvid connectors test`, `corvid connectors auth`, `corvid jobs loop status`, and `corvid jobs approval approve` / `deny`.
- **Flags:** `--queue` on `jobs run`, `pause` and `resume`; `--workers=all` on `drain`; `--max-concurrent` on `jobs limit set`; and `--format=json` on `contract list`.

Found 2026-12-01 by the runbook audits.

**What shipped.**
- **A test:** `cli_reference_doc::the_cli_docs_name_only_commands_and_flags_that_exist` runs every `corvid` line in those pages' code blocks with `--help`. The command must exist, and every `--flag` the line shows must appear in its help. A trailing positional value, such as `grant reviewer`, is allowed only after a command that takes no subcommand, so a made-up subcommand cannot pass as one.
- **The corrections:** each wrong line now shows the real command:
  - `jobs approval decide --decision approve|deny`;
  - `jobs limit set --scope global --max-leased`;
  - `jobs loop usage --job`;
  - `contract list --json`;
  - `connectors check|run|oauth`;
  - the installer's `--uninstall` / `-Uninstall`.

  A line with no counterpart was removed.

**Not done.** The guard checks names and flags, not the order of positional values (`jobs inspect <id>` passes although the command takes `--job`). That is filed under the existing CLI-docs item.
