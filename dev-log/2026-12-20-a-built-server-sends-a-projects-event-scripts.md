# A built server sends a project's own event scripts

**What.** `corvid build --target=server` refused a project whose `src/events.cor` was compiled to `target/wasm/events.js` and `events.wasm`, naming the files and pointing to `corvid serve`. Now a built server sends them as `corvid serve` does. That covers the same bytes at `/target/wasm/events.js`, `events.wasm` and, when it was built, `events.quantity.js`, each with its type. Its route runner gives each page the script the one rule in `corvid_runtime::page_scripts` picks: `events.quantity.js` for a page whose only controls are quantities, `events.js` for any other page with controls. The refusal is retired.

**How.**
- **One choice, two servers.** Which of a project's compiled scripts a server sends was decided inside `corvid serve`. A first commit, a pure move, lifts it into `corvid_driver::project_event_scripts`. That function owns which files, the quantity-page rule, and the "rebuild src/events.cor" error, and `corvid serve` calls it with unchanged bytes. The built server calls the same function.
- **Embedded at build.** The build copies each file into the server's folder (`target/server/assets/`), and the generated server embeds it with `include_bytes!`. So a built server is one binary and does not read the project's `target/wasm` at start. A rebuild of `src/events.cor` needs a rebuild of the server.
- **Both tags reach the runner.** The runner already read the `events.js` tag from `CORVID_EVENTS_SCRIPT_TAG`. It now also reads the quantity script's tag from `CORVID_QUANTITY_SCRIPT_TAG` and passes both to `attach_events_script`, as `corvid serve` passes both from its `PageScripts`.
- **The same refusal.** A program that declares `GET /target/wasm/events.wasm` (or another of those addresses) beside a compiled script is refused by both servers in the same words: `corvid serve` at start, a built server at build. The sentence is `project_event_scripts::asset_route_taken`.

**Found.** No test served a project with its own compiled event scripts on either server: the only test of those files checked the web bundle. The new test is the first.

**Tested.**
- `crates/corvid-cli/tests/a_built_server_sends_every_page_script.rs`:
  - new `a_project_with_its_own_compiled_event_scripts_is_sent_them_by_both_servers`: a project with its own `events.js`, `events.quantity.js` and `events.wasm` is served by both servers. The test compares a page with controls, a page of quantities and both scripts whole. It reads the module's bytes and type from each server, and checks that each page loads the script its rule picks. With the quantity tag left out of the built server, it fails on the page of quantities;
  - new `a_program_that_answers_a_compiled_scripts_address_is_refused_in_corvid_serves_words`: both servers refuse, with the same sentence;
  - the existing test of the default script still passes.
- Also run, and passed: the `corvid-runtime` library tests, all of `corvid-driver`, and `corvid-cli` `native_routes`, `the_starter_board_serves_from_both_servers`, `browser_views` and `pages_look_good_by_default`. `cargo check --workspace --all-targets` is clean apart from a warning in another test, fixed in #1061.
- `scripts/*.py` and `crates/corvid-cli/src/serve_cmd/*.js` were searched for `events.js`, `events.wasm` and `events.quantity.js`. The scripts that name them build web bundles or run `corvid serve`, whose bytes are unchanged; none builds a server from a project with its own event scripts.

**Not tested.** A browser running a real `events.wasm`. The test's files are stand-ins with fixed bytes, since what is checked is that both servers send them alike. Compiling `src/events.cor` is held by `build_wasm.rs` and `browser_views.rs`.
