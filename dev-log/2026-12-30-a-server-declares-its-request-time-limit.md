# A server declares how long a request may run

Readiness 412, slice 1 of [a request's time limit is declared](../docs/proposals/a-request-time-limit-is-declared.md). Desktop agreed I write this slice; Desktop builds `corvid serve`'s half of slice 2 and I build the built server's. This pull request is held unmerged until both halves stack on it, so a declared limit is never accepted without being kept.

**What changed.**
- **Grammar.** `timeout: 30s` or `timeout: none` on a server, as a route's first line, or among an action's first lines. `timeout` stays an ordinary name: a line counts only when a number of seconds with `s`, or `none`, follows the `:`, so `timeout: Int = 5` is still a binding. A second `timeout:` in one place is refused.
- **Checker.** E0750 for seconds outside 1 to 3600, the connector's range. W0704 for a server that declares none, on the list of warnings that will stop compiling. E0751 for an action with no limit of its own whose servers declare different ones: every server answers every action, so which limit applied would depend on the server a caller reached.
- **One rule for which limit applies.** `corvid_ast::RequestLimit` (`for_route`, `for_action`), beside a connector operation's own timeout rule. The checker, the contract and both servers call it. `corvid_runtime::request_limit` keeps the clock's rule (`RequestClock`: running time only, each wait of a stream, from zero after a hold) and the `504` sentence, for both servers.
- **Contract.** `timeout_secs` on each route and action. OpenAPI adds `x-corvid-timeout-seconds` and the `504` answer, only where a limit is declared, so a program without one describes itself as before.
- **`corvid upgrade apply`** writes `timeout: 30s` into each server without one, indented as its first line. `upgrade check` lists W0704 as fixed by `apply`.
- **The line is written** into the web starter, the tour, every example, the book, the guides, the README and the reference pages, 64 servers in 50 files, so a program a person copies does not warn. Proposals, release records and learnings keep what they said when written.

**Behavior today.** A program with no `timeout:` behaves as before, with one warning. A declared limit is carried to the contract but not yet enforced by either server; that is slice 2, and why this waits.

**Three tiers.** One line in the server reaches the interface (the contract's `timeout_secs`, so a page can say how long a request may take), the backend (both servers, in slice 2) and an assistant (the action's OpenAPI description and its `504`).

**Found and made stronger.** A server-level `timeout: 30` without its unit was first read as a route and refused with "expected a route"; a server's block holds no bindings, so any `timeout:` there is now read as the limit and a missing unit is named. `upgrade check` listed W0704 for "manual review" although `apply` fixes it; it now names `apply`. The README's and the comparison's line count of the board rose by its one new line, 251 to 252, recounted by the comparison's script.

**Tested (macOS).**
- New: `corvid-types` `tests::request_timeout` (5), `corvid-syntax` `a_request_time_limit_is_declared` (3), `corvid-abi` `a_request_time_limit_is_published` (2), `corvid-runtime` `request_limit` (3), `upgrade_preview::apply_gives_each_server_without_a_time_limit_the_one_it_had`.
- Also passed: `corvid-types` 824 and its other suites; `corvid-syntax` all, `grammar_drift` 4; `corvid-abi` all; `corvid-driver` lib 378 (the error reference regenerated) and `book_snippets_compile` 7; tour catalog 6. From corvid-cli: `upgrade_preview` 7, `a_cases_status_is_checked_where_it_is_written` 2 (its program now declares a limit), `a_run_and_a_serve_show_the_warnings_check_shows` 4, `a_servers_pages_say_their_language_on_both_servers` 2, `fmt` 6 (and `corvid fmt` keeps the lines), `serve_smoke` 35, `build_server` 6, `examples_gallery` 6, `readme_example_runs` 3, `reference_apps` 31, `tour_plays` 3, and the board's starter tests.
- Every example with a server checks with no W0704. Three examples fail on this machine as they did before: two import a `std` copy they do not carry, and one a package that is not locked.
- `cargo check --workspace --all-targets` is clean, and the launch check passes every gate.

**Not tested.** Enforcement: slice 2. Linux and Windows locally; CI runs them.
