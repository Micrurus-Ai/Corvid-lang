# A built server sends every fixed page script, and moves a page on

**What.** A server `corvid build --target=server` makes now sends what `corvid serve` sends a page beyond its forms script:

- `action-progress.js`, which the forms script loads when an action reports progress;
- `project-board.js`, for `ui.card_columns`;
- `activity-history.js`, for `ui.activity_history`;
- the default form-controls script, `events.js`, attached to a page that `std:ui` drew with its entry (`ui.interactive_page`);
- a page made by `ui.redirect_page` that moves on to an address of this application, answered `303` with `Location` and the page still its body.

A project with its own compiled event scripts (`target/wasm/events.js` or `events.wasm`) is refused by `corvid build --target=server` by name, because a built server cannot send them yet. That is better than sending the default script in their place.

**How.**
- **The scripts.** They moved from `crates/corvid-cli/src/serve_cmd/` to `crates/corvid-runtime/src/page_scripts/`. `corvid_runtime::page_scripts::FIXED_SCRIPTS` is the one list. Each entry says whether a program's own `GET` route at its address answers in its place, which only the board script does, as before. `served_by` applies that rule, and `corvid serve` and the generated server both call it.
- **The form-controls script.** The rule that replaces a page's entry with the script's tag moved from `corvid serve`'s `PageScripts` into `corvid_runtime::page_scripts::attach_events_script`, which serve now calls. The build embeds `FORM_CONTROLS_JS` unless the program answers `/target/wasm/events.js` itself, as serve does. The tag goes to the runner in `CORVID_EVENTS_SCRIPT_TAG`, and the runner attaches it before the forms script, in serve's order.
- **The redirect.** The moved-on rule moved to `corvid_runtime::moved_on`. The route runner applies it in `corvid_route_answered`, after the forms script and the look, as `corvid serve`'s reply does. The answer envelope gained an `Html` body for it, and the generated server relays that as `text/html`.

**Decisions.**
- This builds on #969 (the forms script and its imports), as agreed with the session that built it.
- `csrf.js` and `live-actions.js` are in #969's `page_forms`. They are not in this list.
- Whether a script yields to a program's route is kept per script, as data. Widening that to every script would change an answer under `corvid serve`.

**Tested.**
- `crates/corvid-cli/tests/a_built_server_sends_every_page_script.rs` sends the same requests to both servers and compares them whole: each fixed script, a page that moves on, and a page that moves off-site. Run with the new routes and the `303` taken out, it fails on the first script.
- The same test compares a page with controls and `events.js` on both servers. Built without the default script, it fails on that page.
- A second test makes sure a project with compiled event scripts is refused, by name, with no server written.
- `corvid_runtime` unit tests cover the yield rule, the moved-on rule, and the form-controls rule. The form-controls rule had no unit test before; it now has two, including the quantity choice.
- Also run: `native_routes`, `serve_activity`, the board tests, the starter-board both-servers test, the books' saved-form test, `scripts/check_fan_out_progress.mjs`, and the corpus gate.

**Not tested.** No browser drove a built server's progress panel or board drag; the bytes are compared, not run.

**Open.** Embedding a project's own compiled event scripts, so such a project builds as a server. This is on the roadmap item.
