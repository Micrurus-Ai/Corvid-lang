# Every `corvid` command on a reader page is parsed by the real command line

**Date:** 2026-12-17

## Why

Market-readiness item 100: nothing checked the commands in the guides
against the binary. The auth guide had shown four flags that do not exist.
The one check there was, `cli_reference_doc`, covered two pages (the CLI
reference and the jobs guide), and it ran `corvid <path> --help` and looked
for each `--flag` in the help text. It could not tell a missing required
flag, a flag on the wrong subcommand's level, or a value of the wrong kind.

## What changed

- **A test in the binary's own crate**,
  `cli::reader_page_commands::every_corvid_command_on_a_reader_page_is_one_corvid_takes`
  (`crates/corvid-cli/src/cli/reader_page_commands.rs`). It builds the same
  clap command `main` parses with (`help_groups::grouped(Cli::command())`)
  and calls `try_get_matches_from` on every `corvid ...` command in a shell
  block (`console`, `sh`, `bash`, `shell`) of the README, `docs/` and
  `learnings/`. One definition of the command line, no second parser: the
  test lives in the binary crate because `corvid-cli` has no library target
  an integration test could import.
- **What it reads as a command**: lines starting `corvid ` or `$ corvid `;
  in a `console` block only `$ ` lines, since the rest is output. `\` joins
  continued lines, comments are dropped, quotes are removed as a shell
  removes them, and `&&`, `|`, `;` and redirections end a command (so
  `corvid new hello && cd hello && corvid run` checks both commands). A
  summary line is checked as each form it stands for: `--format
  mermaid|json` becomes two commands, and `[--dry-run]` is the flag.
- **Placeholders**: `<file>` is passed as the value it stands for. The one
  allowance is a typed value: a refusal whose only fault is that `<ms>` is
  not a number is accepted, because the reader's own value is what will be
  checked. `--help` and `--version` are accepted.
- **Pages left out, and why** (`NOT_READER_PAGES`): `dev-log/`,
  `docs/archive/`, `docs/proposals/`, `docs/roadmap/`, the two roadmap
  files and the phase-43 list, `docs/phases/`, `docs/launch/`,
  `docs/internals/`, `docs/meta/` and `docs/releases/`. They record what
  was planned or shipped at the time; a command in them may name what no
  longer exists on purpose.
- **The old test is removed.** `tests/cli_reference_doc.rs` checked a subset
  of the same lines less strictly; keeping both would be two extractors of
  the same commands.

## What the first run found: 46 commands `corvid` refuses

Each was a page bug; the pages now show the real command, and where a page
described something not built, it says so.

- `docs/guides/connectors.md`: `connectors run <connector> <op>` (takes
  `--connector`, `--operation`, `--scope`); `connectors oauth <provider>`
  and `oauth google` (the command is `oauth init gmail --client-id`, and the
  `CORVID_GMAIL_OAUTH_*` variables it showed are read by nothing);
  `verify-webhook --signature/--body/--timestamp` (it takes `--header
  Name=value`, `--body-file`, and `--within-seconds` for Slack). The page
  now says finishing an OAuth sign-in from the command line is not built.
- `docs/developer-production-guide.md`: `connectors run gmail send-email
  --mock '{...}'`.
- `docs/guides/debugging.md`: `connectors test <name> --verbose` does not
  exist; the page shows `connectors check --baseline --observed --narrate`
  and says a side-by-side run of the three modes is not built.
- `docs/operations/receipts-and-signing.md`: rewritten to what signing does.
  `--sign` takes a key path (or `CORVID_SIGNING_KEY`); verification is
  `receipt verify-abi --key`, not `receipt verify <binary>` or `--pubkey`;
  `auth keys rotate --new-key` is about API keys, not build signing. The page
  had promised `.dsse`, `.claim` and `MANIFEST.toml` files beside the
  library, a `[signing]` config block and a `corvid doctor` key check, none
  of which exist; it now says the signed build-input receipt is not built.
- `docs/guides/ffi-c-rust.md`: `receipt verify-abi --pubkey` is `--key`.
- `docs/security/model-overview.md`: `build --sign` with no key and
  `receipt verify <path>` with no key.
- `docs/reference/cli.md`: `build <file> --sign`, `bench <file>` (no such
  command), `receipt verify <path>` without `--key`, `auth keys
  issue|revoke|rotate` and all ten `approvals` subcommands without their
  required flags, `package publish` without its required arguments, and
  `connectors oauth` without `init`.
- `docs/guides/performance.md`: `bench src/main.cor` and `bench compare
  --source ...`; the page says benchmarking your own program from the
  command line is not built.
- `docs/guides/persistence.md`: `approvals inspect` without `--tenant`,
  `approvals export --since` (it is `--since-ms`).
- `docs/guides/jobs.md`: `jobs wait-approval` without its three required
  flags.
- `docs/guides/observability.md`: `observe cost-optimise` without the agent.
- `docs/reference/guarantees.md`: `contract list --format=json` is
  `--json`.
- `docs/external-trials/application-build-trial.md`: `jobs enqueue --kind`
  is `--task`.
- Two lines in `learnings/2026-12-11-upgrade-check-lists-what-will-stop-compiling.md`
  were the command's output in a `console` block, not commands: the test
  now reads only `$ ` lines there.

## Tested

- `cargo nextest run -p corvid-cli --bin corvid reader_page_commands`
  before the page fixes: the page test failed with 46 refusals (the list
  above). After: 3 passed, 352 commands checked.

## Not tested, and what is still open

- `corvid serve --help` (named in item 100) is help text, not a page line;
  this test does not read it.
- `examples/**/README.md` and `benches/comparisons/*.md` hold `corvid`
  lines too and are not in the checked set; some of them are wrong
  (`connectors oauth init <provider>` without `--client-id`, `observe drift
  --from`). Widening the set to them is the next step.
- Commands in untyped fences and `text` blocks are not read.
- The test checks that `corvid` accepts each command's shape, not that the
  command succeeds when run.
- The full workspace suite was not run here; CI runs it.
