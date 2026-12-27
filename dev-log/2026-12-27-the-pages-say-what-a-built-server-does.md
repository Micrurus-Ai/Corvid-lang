# The pages say what a built server does

Five outside testers each built an application on `0.2.7-beta.2` and compared `corvid serve` with a built server. They found pages that contradict the software (readiness items 675, 699, 701 and 703, and the pages' half of 673 and 681). For each one the truth was read from the code and its tests, and run where it could be; the pages now say that one thing, and each has a test or a check behind it.

## What was true, and what changed

1. **Development sign-in on a built server.** The README said a built server signs people in through a provider only. It takes `--dev-sign-in` (`server_render.rs`, the one argument a built server reads; `a_built_server_signs_in_for_development.rs`). The README says so, `what-works-today.md` has a row for it, and `docs/guides/auth.md` no longer says a built server "always has" a data directory: it has one or `CORVID_SERVE_STATE=memory`.
2. **Recorded answers on a built server.** `docs/reference/cli.md` said `[models] answers` does not reach a built server without `CORVID_RECORDED_ANSWERS_DIR`. It does: `recorded_answers_for_built_program` reads the `corvid.toml` the build placed beside the route runner and the `answers/` beside that (`corvid-runtime/src/llm/answer_source.rs`, `build/answers_beside.rs`; `native_route_recorded_answers.rs` starts the server with nothing set). `recorded-answers.md` had the same stale sentence in its section on unrecorded questions. Both are corrected, and `recorded-answers.md` now says, once, that the folder beside the binary is a copy made at build time, with the three ways an answer added later reaches a built server. The first-application chapter says which server reads what.
3. **Undo, cost and an assistant's reason.** `cli.md` said a built server does not serve `POST /__activity/<id>/undo` and does not record `cost_usd` or `assistant_said`. Both work (`built_server_undo.rs`, `an_assistants_cost_and_reason_are_recorded_alike_on_both_servers.rs`), as `what-works-today.md` said. `cli.md` is corrected.
4. **The Python guide.** The built server is `target/server/<stem>_server` (`server_binary_path_for`), not `target/server/main`. Since #1443 a built server keeps one Python host, so the guide's "starts Python and imports its modules each time", its timing of that, and "keeping Python warm is planned" were all stale. The guide now says module state lasts between requests, calls take turns, and what happens to a file changed after the build: a new start refuses, a running server keeps the module it imported. The old timing is removed and no new one is given: none was measured with the host.
5. **The reading club.** Its README said a native server build refuses `form_for`. It builds and draws the form. The README now shows the build and the start, and the reading club's test walks the same morning on the built server.
6. **The building chapter.** It called the server target a "wrapper for a native entry agent" and sent the reader to `corvid serve` for routes. It has a new section, "Building and starting a server": what a built server is, the build (Rust, what the first build costs, what it writes), the settings it refuses to start without, and how long it takes to listen and how to wait. It does not name the route runner's file or say that the two builds replace each other's `target/bin/main`: #1470, open when this was pushed, gives the runner its own name, so the chapter says only that the runner is under `target/bin/`.
7. **W0702 and the first application.** The warning is right: the checker warns for a server with `html` routes and no `page language:` line (`checker/page_language.rs`), as the browser chapter documents, and it does not look inside the text a route returns. The chapter's program now carries the line and draws with `ui.page`. Seven more servers in the browser chapter and the authentication guide had `html` routes and no line; each has it now. No example under `examples/` lacked it.
8. **A plain build of a server program.** Its own commit: the message gives the `--target server` line and lists agents only.
9. **Other statements about a built server.** `action-runs.md` said a built server gives no run receipts and that a run's `returned` state is not built; both are built and tested, and the page now says where runs are given. `cli.md` listed `live` among the routes a server build refuses; it serves them. `what-works-today.md` said approvals work on a built server "for its JSON answers" two rows above the row that says it shows the pages. `docs/guides/backend.md` said streaming and WebSockets are after 1.0. The refund API's README called its server "transitional". `docs/developer-production-guide.md` said a server build writes a `manifest.json`; only the WebAssembly target writes one.

## Decisions

- **The chapter's commands are run from the chapter.** The reading club's test reads the two lines under the chapter's marker and runs them as written, changing only the port to one the system picks. A second copy of the commands in a test would drift from the page. The reading club's README shows the same two lines, and the test holds them equal.
- **One example for the README's claim, the reading club's page and the chapter.** The README sends a reader to the reading club and says a built server takes the flag; the test that proves it is the reading club built as a server. No new program was written for the chapter.
- **The book's check fails on a warning, for every program it runs.** `book_runs.py` runs `corvid check` on each whole program first. A warning exits zero, so the check passed a program the checker advised against.
- **A check for contradictions, in the launch check.** `gate_built_server_pages` reads the front page, the reference, the guides, the book and each example's page. It fails when a page names a file under `target/server/` the build does not write, and when a sentence about a built server says something is not served, not recorded, refused or not there yet while `what-works-today.md` says that thing works on one. It reads words: it finds a contradiction only where the row's first column names the address, flag, field or function in code. Run on `main`'s pages it finds three of the testers' findings (undo, cost and `form_for`); it does not see the README's sentence, the recorded-answers sentence, or a file named in a drawn folder tree.
- **`own_agent_names` leaves out calcs and actions for `corvid run` too.** The same list is printed by `corvid run`. Any agent can still be named with `--agent`; the list is what is offered.
- **The limits are written as limits.** That a built server reads a copy of `answers/`, and that a running server keeps a changed Python module, are said plainly with what to do. None was changed here: each is a behaviour question with its own item.

## Measured

One machine: a 4-core Xeon Silver 4208 under WSL2, Rust 1.98.1, a debug build of Corvid from this branch, 2026-12-27. The program is the first application's, from the chapter, with an `agent main` added. One run each unless said.

- `corvid build src/main.cor --target server`, the server's Rust libraries compiled from nothing in an empty cargo target directory, the libraries already downloaded: 1 minute 27 seconds. Cargo's own part was 1 minute 13 seconds.
- The same build again: 1 minute 15 seconds, of which cargo's part was 17 seconds. The rest is the route runner, compiled and linked each time (217 MB, a debug runtime).
- From starting the server to `GET /readyz` answering `200`: 0.36 to 0.51 seconds over six starts. The testers reported about four seconds; none of these starts had Python to start.
- The five testers' first builds took five to seven minutes, on a shared machine, downloading the libraries. That is their report, not a measurement made here.

## Found, not fixed here

- **A built server started after a plain build runs the plain program as its route runner.** After `corvid build src/main.cor` replaced `target/bin/main`, the server built before printed `listening: http://127.0.0.1:18080` and then the program's own output, `shelf`, where it should have refused to start. This is item 663, which #1470 fixes by giving the runner its own name and checking its checksum at start. Seen once here; not fixed here.
- **`corvid` run with no `CARGO_TARGET_DIR`, from a checkout whose compiler was built into another directory, rebuilds its runtime library into the checkout's own `target/`, and then says the library "still holds a different runtime than this compiler was built with".** It built 2.1 GB into this worktree twice before the cause was seen. It is a developer's case only (an installed `corvid` carries its library), and the message's advice, to rebuild the compiler, does not help.
- **`scripts/test_book_runs.py` was run by no CI step.** `scripts/test_launch_check.py`, which CI runs, now runs its tests too. A step of its own in the workflow would be clearer; the workflows are the native session's.
- **`corvid doctor` names three of a built server's settings** (`CORVID_PORT`, `CORVID_HANDLER_TIMEOUT_MS`, `CORVID_MAX_REQUESTS`), not the ones a server refuses to start without. One tester found `CORVID_PORT` only there.
- **The "Built servers" section of `docs/reference/cli.md` is two paragraphs of several thousand characters each.** Every sentence in it was true or is now, and it is still hard to read; it wants a table per address.
- **`docs/developer-production-guide.md` and `docs/guides/backend.md` are older than most of what they describe.** Only their statements about a built server were corrected. The rest (the middleware list, `corvid migrate status --dir`, the "out of scope for v1.0" list) was not checked.
- **The examples' runbooks under `examples/backend/*/ops/`** mention a built server's `/metrics`; not checked.
- **No timing of a Python call on a built server has been made since the server began keeping Python.** The guide's old numbers are removed and none replaces them.
- **The new launch-check gate does not see a file named in a drawn folder tree** (`server/main` under `target/`), which is how the Python guide named the wrong file.

## Tested

All in WSL, under the build lock, with this worktree's sources touched and its compiler and runtime library rebuilt first.

- `corvid-driver --lib`: the three new tests of the message, the existing one, and the two `corvid run` tests that print the same list: 6 passed.
- `corvid-cli --test reading_club`: 2 passed. The second builds the reading club with the chapter's two lines, checks the answers were copied, asks `/readyz`, and walks the member's morning: the form, a nomination, an assistant's nomination.
- `corvid-cli`: `docs_drift_gate`, `messages_name_no_internal_tasks`, `readme_example_runs`, `the_first_application_chapter_runs_what_corvid_new_prints`, `unrecorded_answer_falls_back`, `the_books_saved_form_is_not_sent_twice`, `install_guide`, `the_first_project_has_one_name`: all passed. The unit tests that parse every `corvid` command on a reader page: 5 passed.
- `corvid-driver --test book_snippets_compile --test book_outside_world_pipeline`: 9 passed.
- `python3 scripts/launch_check.py --book-programs-with <corvid>`: 36 programs run offline, none warned about.
- `python3 scripts/launch_check.py --on-a-pull-request`: every gate passes, the new one among them. `python3 scripts/test_launch_check.py`: 57 tests, the book check's among them.
- The new gate, run on the pages as they are on `main` with this branch's `what-works-today.md`: it fails, naming the undo sentence, the cost sentence and the reading club's `form_for` sentence.
- `cargo check --workspace --tests`: finished with no error. The first attempt failed on dependencies whose files had been pruned from the shared target directory; their fingerprints were removed and it was run again.
- By hand, in a scratch project: the first application's program checks with no warning; a plain build of it gives the new message; the built server refuses to start with nothing set, with only `CORVID_SERVE_STATE=memory`, and with only `--dev-sign-in`, naming what is missing each time; with the chapter's line it listens, serves the page with `lang="en"`, `/auth/dev`, `/readyz` and `/healthz`; a recorded answer is used; an answer added to the project's `answers/` afterwards is not; the same file copied to `target/bin/answers/` is used by the next request with no restart; the server and `target/bin/` copied to another directory start and serve; started from another directory, the server refuses, naming the database file it looked for; a server build writes no `manifest.json`.

## Not tested

- The new tests of the message were not seen to fail before the change. The two that hold the server line name a sentence that did not exist; the one about a calc holds what the tester's output showed was wrong.
- Python on a built server: nothing here ran a server whose program imports Python. What the guide now says comes from #1443's tests (`a_built_server_keeps_python_warm.rs`), the runtime's check of a changed file (`python_calls.rs::check_project_files`), and one tester's report that a running server kept its module.
- Windows and macOS. The chapter's PowerShell form of the start line was not run.
- A real provider, a real model, a browser.
- The whole test suite. Only the tests named above were run; CI runs the rest.
