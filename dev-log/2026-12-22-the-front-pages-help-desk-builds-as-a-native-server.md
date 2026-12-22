# The front page's help desk builds as a native server

Readiness item 45 was done when `examples/project_board` and the help desk app build and serve natively, with the interpreter's results.

**Where it stood.** The board is the starter `corvid new board` writes from `examples/project_board`. `the_starter_board_serves_from_both_servers` already built it as a native server and sent both servers a morning's work, in order. The help desk, the README's lead example, was tested under `corvid serve` only.

**What.**

- `readme_example_runs::the_lead_example_builds_as_a_server_that_answers_as_serve_does` sets the help desk up twice, once per server, from the README itself: its program, the two files it says to save, and its commands before `corvid serve`. It builds one copy as a server and sends both servers the README's two requests and a third ticket. The answers must be equal, and the first must be the README's.
- The built server is started with `CORVID_RECORDED_ANSWERS_DIR=answers`. A built program does not read `corvid.toml`, by design (`docs/reference/recorded-answers.md`). Started without it, the built server answered `500` and its log named that setting.
- The setup the README test did inline is now `prepared()`, shared by both tests.

**Weakness found and fixed.** Building the board printed `warning: function has_empty_segment is never used` from the Rust that `corvid build` writes. The server holds a copy of `corvid_runtime::route_path`, and that function is one only `corvid serve` calls. A person building cannot act on a warning about generated code, so the copied module now allows unused items, with the reason beside it. `a_built_server_compiles_without_warnings` builds the board as a server and fails on any warning. It failed before the fix with that warning.

**Tested, on this Mac.** `readme_example_runs`: 3 passed. `a_built_server_compiles_without_warnings`: passed, and failed before the fix.

**Not tested.**

- The help desk against a live model. Both servers answer from the README's recorded answers.
- The board's test was not rerun here: it is unchanged, and CI runs it.
