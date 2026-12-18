# A built server sends the forms script

**What was weak.** A form to an action, or to a route that changes something, carries a `corvid_csrf` field that a page script (`action-forms.js`) fills from the CSRF cookie. `corvid serve` attached that script; a server built with `corvid build --target=server` never did, and never served it. So on a built server every signed-in person's form was sent with an empty token and refused: the starter board, built natively, could be used only through a program or an assistant. #917 (mini-pc) made `corvid serve` attach the script to a page that is a fragment too; CI then failed `native_routes`' both-servers check, because the built server still sent none. This finishes #917, whose built-server half was not pushed.

**What changed.**
- `corvid_runtime::page_forms` holds the script (moved, not copied, from `corvid-cli`), `script_tag` (its integrity tag) and `attach_forms_script`, the one rule for which pages get it (a form to an action, a form region, a route form) and where (before `</body>`, or at the end of a fragment).
- `corvid_driver::forms_script::forms_script_for(contract)` writes what the script is told about the program's actions. `corvid serve` and `corvid build` both call it, so both send the same bytes.
- `corvid serve` calls the shared rule and tag instead of its own.
- A built server embeds the script, serves it at `/target/wasm/action-forms.js`, and passes its tag to the route runner in `CORVID_FORMS_SCRIPT_TAG`; the runner attaches it before the look, in `corvid serve`'s order.

**Tested.**
- `native_routes::a_browser_is_answered_alike_by_both_servers` now also fetches the script from both servers and requires the same bytes; its "a page of forms" case failed on #917 alone (CI) and passes.
- `the_starter_board_serves_from_both_servers` compares the board's pages whole; its check that the built server sends no script fired, as it was written to when this landed.
- `page_forms`' own tests (2), every `corvid-cli` test file that mentions the script or the token (18 files, 110 tests), `corvid-driver`'s build tests (10), and `cargo check --workspace --all-targets`.

**Not tested.** A browser sending a form to a built server; the tests compare what both servers send and check the token field is filled by the same script. The other page scripts (`events.js`) and the `303` for a page that moves on are still `corvid serve` only; the backend roadmap says so.

**Found in review (Mac), fixed before merge.** `action-forms.js` begins with two static imports, `./live-actions.js` and `./csrf.js`. A built server served only the script, and a browser fails a whole module whose static import cannot be fetched, so the script would never have run there. `corvid_runtime::page_forms::FORMS_SCRIPT_IMPORTS` now holds both modules; `corvid serve` and the built server send them from it. `every_module_the_script_imports_is_sent_with_it` walks the static imports of the script and of each module and fails if one is missing; `native_routes` fetches each from both servers and requires the shared bytes, and failed (`404` for `live-actions.js` on the built server) without the new routes. The comparison of the script's own bytes could not see this: only checking what the script loads could.
