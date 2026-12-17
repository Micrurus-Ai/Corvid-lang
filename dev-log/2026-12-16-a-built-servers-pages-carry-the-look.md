### A built server's pages carry Corvid's look

**Why.** `corvid serve` adds Corvid's stylesheet to an `html` route's page that brings no styling of its own, with the values the page declares (`ui.accent`, `ui.corners`, `ui.typeface`). A built server sent the page as the handler wrote it, so an application that looked finished under `corvid serve` was unstyled once deployed, and a declared value was dropped without a word (issue #681, found giving a built server its failure pages).

**What changed.**
- A refactor commit, no behavior change: the declared-look step (`with_the_look_it_declares` and its helpers) moved from `serve_cmd/browser_asset.rs` to `corvid_runtime::page_look`, beside the stylesheet whose values it sets. `browser_asset.rs` re-exports it under the same name. That file mixed serving assets with rewriting a page; the two share no state.
- The route runner applies it to an `html` route's answer before printing it. A value it cannot use is answered `500` with the sentence `corvid serve` gives, "This page could not be shown: ...", and the reason goes to the log. The page is not sent with the default in its place.

**Found and filed** (backend and AI roadmap, under the built server's callers):
- `std:ui` is not built as native code: the build refuses its `join` on a list of strings. So a built server serves only pages written out as text. The test below writes the marks `std:ui` would write, by hand, for that reason.
- A built server attaches no page scripts and does not answer a page that moves on with `303`. Only `std:ui` writes those marks, so no program reaches it today.

**Three tiers.** The interface's look is one step in the runtime, applied by both servers. Nothing changes for the backend or for an assistant, which is answered JSON.

**Tested.** `a_built_server_gives_a_page_the_look_corvid_serve_gives_it` (`crates/corvid-cli/tests/native_routes.rs`) asks both servers for five pages and compares status, content type and body: a plain page, one declaring an accent, corners and a typeface, one with its own styling, and two with a value Corvid refuses. It failed before the runner's change (the built page had no link) and passes after. `keep_the_look_change_a_colour` and `pages_look_good_by_default` pass with no test changed after the move.

**Not tested.** No page made by `std:ui` itself was served by a built server, because it does not build there. No browser was driven.
