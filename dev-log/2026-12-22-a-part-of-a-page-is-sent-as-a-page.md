# A part of a page is sent as a page

Readiness item 285, issue #1200. Proposal: `docs/proposals/a-part-of-a-page-is-sent-as-a-page.md`.

## What was built

- **`corvid_runtime::page_part`** (new): what counts as part of a page (no `<html>`, `<head>` or `<body>` start tag, read in any case and never `<header>`, and no doctype at the start after white space and comments); how it is finished (the head `ui.page` writes, a title, the part in `main` unless it has one); and which requests take it as it is (`Sec-Fetch-Dest: empty`, `HX-Request: true`).
- **`page_look::with_the_look_it_declares`** takes a `PageRequest` (the route and whether a script fetched it) and finishes a part first, so the language (`page_language::with_language`), the icon and the look are added by the steps that already add them to every page. Both servers call it; there is no second copy.
- **`corvid serve`** reads the two headers in `run_route` and passes what they say to `reply::finish`. **A built server** hands an `html` route's runner the two headers' values as a JSON object (`CORVID_PAGE_FETCH_HEADERS`; the names come from `page_part::FETCH_HEADERS`), and the runner decides with `page_part::fetched_by_a_script_from_json`, the same rule.
- **`Vary: Sec-Fetch-Dest, HX-Request`** on the answer that carries the page a route returned, on both servers (`page_part::VARY`), including a refusal page and a page that moves on.
- `page_language::start_tag_name_end` is the one tag finder both modules use (it was `html_name_end`, for `<html>` only).

## Decisions as built

- **Finish, not warn.** The compiler sees only a literal part; one built by a function (`ui.text(reason).html`, `form_for(...)`) is invisible to it. A warning would miss most cases and still leave the author wrapping by hand.
- **The title.** The first heading's text; else the part's text, cut at a word to about 70 characters (never inside an entity); else the route's path. Comments and the contents of `script`, `style` and `template` are left out before the heading is looked for, so a heading inside a script's string is not the title. Entities stay as written; a `<` or `>` left in the text is written `&lt;`/`&gt;`. A part with its own `<title>` keeps it, and none is added.
- **Script fetches.** `Sec-Fetch-Dest` is set by the browser and cannot be set by a script, so it tells a `fetch` from a navigation reliably; `HX-Request` covers htmx on a browser too old to send it. `Accept` cannot tell a script's `fetch` from `curl` (both `*/*`). A request that says neither gets the whole page, the one a person can use.
- **Order.** The page scripts are attached first, as before, so a part with a form gets its script, now inside the finished page's `main`.
- **Stability.** This changes what a correct program's route sends (Meaning on `docs/stability.md`). The release note is `docs/releases/next-a-part-of-a-page-is-sent-as-a-page.md`. The page says the owner approves a change of meaning in writing; the pull request is not queued until then. No warning was shipped a release ahead.
- **Only a page a person reads is finished.** The first rule finished every request but `Sec-Fetch-Dest: empty`. Running the tests showed a program answering `/favicon.ico` from an `html` route, which a browser loads with `Sec-Fetch-Dest: image`; a document around an icon's text helps nobody. So a request whose `Sec-Fetch-Dest` names anything but `document`, `iframe`, `frame`, `embed` or `object` gets the part as it is.

## The three tiers

- **Interface.** Every page a person opens says its language when the server declares one, has a title and a `main` landmark, and has the look. A page script that swaps parts in gets parts.
- **Backend.** One function decides, for both servers.
- **AI.** An assistant using declared actions gets typed data: unchanged.

## Tested

- **Seen failing first.** With the source changes taken out (`git apply -R` of the `crates/*/src` diff) and the tests kept, `a_part_of_a_page_is_sent_as_a_page_on_both_servers` failed (`/bonjour` came back as `<h1>Bonjour</h1>`) and `a_servers_pages_say_their_language_on_both_servers` failed (`/fragment` had no `<html lang="fr">`); `check_names_the_server_whose_pages_say_no_language` passed, as it should. With them back, both pass.
- `a_part_of_a_page_is_sent_as_a_page_on_both_servers` (new): one program served by `corvid serve` and as a built server; seven routes (a heading, a sentence, a `status 422` refusal, `<header>` with a heading whose text needs escaping, an image with no text, a whole page, and a server with no `page language`), each asked four ways a page is opened and compared as whole bodies with status and `Vary`, and four ways a part is fetched (`Sec-Fetch-Dest: empty`, `HX-Request: true`, both with `Accept: text/html`, `Sec-Fetch-Dest: image`).
- corvid-runtime library tests for `page_part`, `page_look`, `page_language`, `page_icon`, `page_forms`, `page_scripts` and `page_answer`: 26 passed, 8 of them new (`page_part`).
- corvid-cli integration tests, with nextest: first `a_part_of_a_page_is_sent_as_a_page_on_both_servers`, `a_servers_pages_say_their_language_on_both_servers`, `an_html_route_refuses_with_its_status_on_both_servers`, `browser_views`, `native_routes`, `serve_smoke`, `pages_look_good_by_default` (76 run, 74 passed; the 2 that failed held a text answer's exact body and were changed); then 22 more test files with `-> html` routes (131 run, 122 passed; the 9 that failed read an `html` route's text answer exactly and were changed to read it from `<main>`); then the 12 changed files again: 105 run, 105 passed.
- corvid-driver: `book_snippets_compile`, `a_refusal_page_that_moves_on_is_refused_at_check`, `blank_forms`, `native_forms`, `action_forms`: 36 passed.
- `cargo check --workspace --tests`: clean.
- `python3 scripts/launch_check.py --book-programs-with target/debug/corvid`: 36 book programs found, every gate passes (the new book section's program is among them).
- **The accessibility walk** (`scripts/accessibility_walk.py --url`, axe in Chromium, light and dark) on a program whose `/` returns `<h1>Bonjour</h1><p>Bienvenue. <a href="/refus">Refus</a></p>` and `/refus` returns `status 422 "<p>…</p>"`, with `page language: "fr"`. Before: `document-title`, `html-has-lang`, `landmark-one-main` and `region` on both pages, and `page-has-heading-one` on `/refus`. After: none of the first four; `page-has-heading-one` on `/refus` remains (the part has no heading, which is the author's), and `link-in-text-block` appears on `/` now that the look reaches the page (filed as 309).

## Not tested

- The rest of the workspace's tests; CI runs them (`full-ci`). Other tests that read an `html` route's text answer exactly may need the same change.
- A real htmx page swapping a part in, and a browser's own `fetch`: the headers they send were sent by hand in the test, not by a browser or htmx.
- The walk over every example (`--every-example`).
- The owner approved the change of meaning on 2026-12-23, to ship in 0.2.7 without a warning release (recorded on the proposal).

## Filed

- 307: a page that begins with a doctype and leaves out `<html>` is sent without the declared language.
- 309: a link in a sentence is told from the text around it only by colour, in Corvid's look.
