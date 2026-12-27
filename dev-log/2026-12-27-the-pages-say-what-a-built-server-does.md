# The pages say what a built server does

Five outside testers each built an application on `0.2.7-beta.2` and compared `corvid serve` with a built server. They found pages that contradict the software (readiness items 675, 699, 701 and 703, and the pages' half of 663, 673 and 681). For each one the truth was read from the code and its tests, and run where it could be; the pages now say that one thing, and each has a test or a check behind it.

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

MEASURED

## Found, not fixed here

FOUND

## Tested

TESTED

## Not tested

NOT_TESTED
