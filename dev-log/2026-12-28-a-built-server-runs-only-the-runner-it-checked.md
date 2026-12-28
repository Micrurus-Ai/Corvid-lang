# A built server runs only the route runner it checked

Readiness 752, found with 740. Proposal: `docs/proposals/a-built-server-runs-only-the-runner-it-checked.md`.

## What was wrong

A built server compared its route runner's SHA-256 with the one it was built with once, before it listened. Each request, check and background run then started the file at that path again, in 24 places that each wrote `Command::new(HANDLER)`, so a runner replaced while the server ran was started unchecked. Seen before the fix: a server whose runner was replaced by the plain program of the same source answered `200` from it.

## What changed

Every start of the runner goes through `handler_command()` in the server's source (`server_render.rs`), and the templates that start one (`live_socket_template.rs`, `run_receipts_template.rs`, `server_start_template.rs`, `python_host_template.rs`) call it. It reads the runner's size, modified time and, on Unix, its device and inode; it hashes the file again only when those changed. A runner whose checksum does not match is refused, and its stamp is kept so it is not hashed again for every request while it stays replaced. `check_handlers` at start uses the same function, so there is one rule.

A request to a refused runner is answered `500` as a runner that cannot start is, and the server's failure line says why.

## A test that relied on the gap

`build_server_emits_runnable_local_http_binary` checked that a failing runner's error (a URL, a file path) stays out of the answer's body by writing a failing shell script over the runner once the server listened. The server now refuses that script, so the check builds a server of its own whose route fails on a line holding the URL and the path, and holds the same body and the same log. It runs on every system now, where the script ran on Unix alone.

## Decisions

- Not a hash before each start: a runner is tens of megabytes.
- Not a private copy of the runner: a runner finds its tools, Python, models and answers beside itself (`current_exe`, six places in the runtime).
- Not `fexecve`: Linux only.
- What the metadata check does not catch is written in the proposal: someone who keeps the size, time and file identity. That person can change the server itself.

## Tested

- `a_runner_replaced_while_the_server_runs_is_never_started` (new): `200`, then the runner replaced by rename with another build's file gives `500` twice, then the right bytes put back give `200`, and the log says why. Before the change it failed: the replaced runner answered `200`.
- `build_server` (6), with its leak check reworked as above.
- These pass with it: `a_built_server_compiles_without_warnings` (it caught the templates' unused `Command` imports), `a_built_server_keeps_python_warm`, `a_killed_built_server_s_calls_end_at_the_next_start`, `a_live_page_holds_an_optional_field`, `a_built_server_can_be_told_to_keep_nothing`, `a_built_server_is_ready_only_when_its_stores_answer`, `a_built_server_signs_in_for_development`, `a_program_and_its_server_build_side_by_side`.

Not tested: Windows, where the stamp is the size and modified time alone (CI runs the test there).
