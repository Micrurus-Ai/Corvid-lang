# A built server sends every fixed page script, and moves a page on

**What.** A server `corvid build --target=server` makes now sends what `corvid serve` sends a page beyond its forms script:

- `action-progress.js`, which the forms script loads when an action reports progress;
- `project-board.js`, for `ui.card_columns`;
- `activity-history.js`, for `ui.activity_history`;
- a page made by `ui.redirect_page` that moves on to an address of this application, answered `303` with `Location` and the page still its body.

**How.**
- **The scripts.** They moved from `crates/corvid-cli/src/serve_cmd/` to `crates/corvid-runtime/src/page_scripts/`. `corvid_runtime::page_scripts::FIXED_SCRIPTS` is the one list. Each entry says whether a program's own `GET` route at its address answers in its place, which only the board script does, as before. `served_by` applies that rule, and `corvid serve` and the generated server both call it.
- **The redirect.** The moved-on rule moved to `corvid_runtime::moved_on`. The route runner applies it in `corvid_route_answered`, after the forms script and the look, as `corvid serve`'s reply does. The answer envelope gained an `Html` body for it, and the generated server relays that as `text/html`.

**Decisions.**
- This builds on #969 (the forms script and its imports), as agreed with the session that built it.
- `csrf.js` and `live-actions.js` are in #969's `page_forms`. They are not in this list.
- Whether a script yields to a program's route is kept per script, as data. Widening that to every script would change an answer under `corvid serve`.

**Tested.**
- `crates/corvid-cli/tests/a_built_server_sends_every_page_script.rs` sends the same requests to both servers and compares them whole: each fixed script, a page that moves on, and a page that moves off-site. Run with the new routes and the `303` taken out, it fails on the first script.
- `corvid_runtime` unit tests cover the yield rule and the moved-on rule.
- Also run: `native_routes`, `serve_activity`, the board tests, the starter-board both-servers test, the books' saved-form test, `scripts/check_fan_out_progress.mjs`, and the corpus gate.

**Not tested.** No browser drove a built server's progress panel or board drag; the bytes are compared, not run.

**Open.** The default `events.js` and `events.quantity.js` for a page with form controls, and a refusal by name for a project with compiled event scripts. Both are on the roadmap item.
