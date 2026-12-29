# 2026-12-28: a built server lists its routes as it starts

Readiness item 746, found by an AI tester on the nightly of 2026-12-28.

**What changed.**
- `corvid serve` printed its start-up route list inline in `serve_cmd.rs`. The list is now one function, `corvid_driver::start_routes::start_route_lines(ir, signs_in)`. `corvid serve` prints its result, and a built server gets it at build time and prints it under `listening:`.
- Desktop owns `serve_cmd.rs` and agreed to the change, with three conditions:
  1. The function sits where the IR already is: in the driver, with no new dependency.
  2. `corvid serve`'s lines stay byte for byte what they were.
  3. Which server answers which path is not a second hand-kept table.
- Condition 3 is held by a test, not by a table. It asks each running server for every path its start lines list, and gets no 404 from either. Both servers answer every listed family, so the function takes no "which server" input.

**Moved.** The rule deciding which route can wait for approval (`approve_reach.rs`) moved, unchanged, from `corvid serve`'s module into the driver, in its own refactor commit, so the build can reach it. Whether a built server signs people in is now one helper in `build/mod.rs`, used where the server is rendered and where its lines are made.

**Three tiers.** This is backend start-up only. A person, or a coding assistant reading the log, sees the same list of paths from either server.

**Tested.**
- New: `crates/corvid-cli/tests/a_built_server_lists_its_routes_as_corvid_serve_does.rs`. Its program has a route, actions with assistants, an approval and sign-in.
  - The expected lines are copied from `corvid serve`'s output before the change. Both servers must print exactly those lines, and every listed path, asked of each server, must answer other than 404.
  - The test fails when the built server prints no list, and passes now.
- Passed: `serve_smoke` (35), driver lib (378), and the CLI files that read what a server prints: `a_built_server_signs_in_for_development` (9), `a_provider_sign_in_needs_the_servers_public_address` (5), `a_session_cookie_is_set_alike_on_both_servers` (2), `a_built_server_can_be_told_to_keep_nothing` (3), `build_server` (6) and `what_python_prints_reaches_the_servers_output` (1).

**Not tested.**
- A program with a route that waits for approval (`@approval` on a route) is not in the new test. That line takes the same tag through the moved rule.
- `corvid serve`'s list on the examples was not compared. They need settings to start; the test program covers each kind of line.
