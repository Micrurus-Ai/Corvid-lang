# Generated pages on a phone, and with a screen reader

A tester with a real browser opened the pages Corvid generates at 375 px and tabbed through them (market readiness items 705 and 707, and the viewport line of 234). Eight things did not hold what "Accessible by default" promises. Proposal: [generated pages on a phone, and with a screen reader](../docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).

## Reproduced first

`scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py` was written before any fix and run in Chromium against a `corvid` built from `main`: 33 of its 49 checks failed, one for each finding at each width. One of those was the check's own mistake (it read a button's colour during a 0.15 s transition and reported 2.89:1 in dark); it now waits for the colour to settle. The rest were the findings.

## What changed

- **One head for every built-in page** (`page_look::built_in_page`). Seven pages were each written by a `format!` of their own, in `approval_pages`, `browser_answers` and `sign_in::dev`, and none had a viewport. All seven are written by the one function now; `page_part` takes the same head from `page_look::HEAD_START`. `ui.page` is Corvid source and keeps its own copy of the two `meta` elements, held equal by `ui_page_begins_its_head_as_a_built_in_page_does`.
- **A table scrolls in its own region** (`std/ui.cor`, `page-look.css`). `render_table` wraps the table in `<div role="region" aria-label="<caption>" tabindex="0" data-corvid-table>`; the look gives it `overflow-x: auto`.
- **A button is drawn as a button** (`page-look.css`). The base button has the field's fill and ink text. A card's controls in `ui.card_columns` and the activity panel keep what they had, by rules of their own.
- **A row's button is named for its row** (`row_buttons.rs`, new, called from `page_look::with_the_look_it_declares`). One pass over the page's tags, as a browser reads them, gives a `button_for` button in a `tr` `aria-labelledby` its own id and the row's header cell or first cell.
- **A live region and a notice** (`page_look::NOTICE_REGION`, `browser_answers::SENT_MARK`, `page_forms/sent-notice.js`). Every page with the look has `<p aria-live="polite" aria-atomic="true" data-corvid-notice tabindex="-1">` first in `main`. A sent form's `303` carries `#corvid-done`; the page script says the button's words and "done" in the region, and puts focus back on the control the form was sent from.
- **A refusal clears as it is corrected** (`page_forms/refusals-clear.js`, `browser_answers::REFUSED_HEADINGS`). The refused form's list carries the heading for every smaller count; the script removes a field's mark, sentence and line when its text changes and shows the heading for what is left.
- **A corrected form goes back to its page** (`action_input::FORM_BACK_FIELD`, `browser_answers::back_of`). Found by the browser check: see below.
- **The browser check runs in CI**, beside the refused-form check (`ci.yml`, one step). `scripts/verify_page_look.py` also holds that no button is drawn as words alone, that a table's region shows focus, and that the empty live region is on the page and takes no room.

## Decisions

- **`aria-label` on the table's region, not `aria-labelledby` the caption.** `ui.table` is a pure function and cannot know what ids a page holds; two tables with one caption would share an id. The label is the caption's own text.
- **Row names on the server, with `aria-labelledby`.** A description (`aria-describedby`) is not in a screen reader's list of buttons, which is where five buttons with one name cannot be told apart. Done where the page is finished, so it holds with no script, and only for buttons Corvid drew.
- **The notice crosses the redirect as a fragment and a kept note, not a cookie.** The server's `303` says only that the send succeeded (`#corvid-done`, never sent to a server, so in no log); the tab keeps which form and its button's words in `sessionStorage`. Either alone says nothing. A cookie would need a second answer shape in a built server's generated code and would be said on some later page when the next page runs no script.
- **Focus returns to the control the form was sent from**, found by the action, the form's place among that action's forms, and the control's name. When that form is gone, focus goes to the notice. Never `body`.
- **Approve and Deny are drawn alike.** A reviewer's page does not lean toward either answer.
- **The refused form's page stays the form.** Drawing the page it was on means running that page's route inside the answer to a post, on two servers that run routes differently. Filed as the stronger form.
- **The redrawn `<select>` without `required` is not a defect**: it has no empty option to be left on. A comment says so where it is drawn.

## Found while building

- **A form corrected after a refusal, and accepted, landed on `405 Method Not Allowed`.** The refused form is drawn at `/actions/<name>`; sent again from there, `Referer` is that address, and the way back was whatever `Referer` named. Reproduced with `curl` on a build of `main` (`303`, `location: /actions/add_item`; `GET` of it is `405`). Every action's form had this. Fixed here: the form drawn again carries the page it came from in a hidden `corvid_back`, read by the one function both servers ask for the way back, only from a form posted from its own address and only as a path of this server. `corvid_back` joins the list of a form's own fields, so an input of that name is now `E0716`.
- **One more `role="status"` on every page broke six browser checks' way of asking.** The live region was first written with `role="status"`. `scripts/verify_trail_guide.py` failed on `main`'s children, and six other checks ask a page for "the status" and would have found two. An application's own tests would have too. The region is a polite live region by `aria-live` now, with no role, and the browser check holds that a page has no status it did not write.
- **`git apply --unidiff-zero` places a hunk by its new-side line number.** Not a product finding: splitting this work into a commit for each finding, a zero-context hunk staged without the hunks before it landed some lines off. The numbers were rewritten for the index before applying.
- **The page script's wait for a live region.** `showLiveReceipt` (a form on a live page) makes its status region and fills it in the same turn, which a screen reader may not say. Not changed here; filed.

## What was tested

All on the build machine (Ubuntu under WSL 2), 2026-12-27, on a `corvid` built from this branch.

- **In Chromium (headless, Playwright):** `verify_generated_pages_on_a_phone_and_with_a_screen_reader.py`, every check, at 375 px and 1280 px, on `corvid serve`. Also `verify_page_look.py`, `verify_refused_form_in_a_browser.py`, `verify_dev_sign_in_page.py`, `verify_action_forms.py`, `verify_trail_guide.py` and `verify_project_board.py`.
- **`corvid-runtime --lib`**, the page modules: the head, the row names, the live region, the sent mark, the headings, the way back, and that each page script reads the marks the server writes.
- **`corvid-cli` tests:** `serve_actions`, `browser_views`, `pages_look_good_by_default`, `serve_failure_pages`, `serve_refusals_in_words`, `serve_approver_page`, `serve_dev_sign_in`, `serve_calc_rules`, `serve_smoke`, `a_form_to_a_signed_in_route_carries_its_token`.
- **Both servers, compared:** `a_part_of_a_page_is_sent_as_a_page_on_both_servers`, and in `native_routes` `a_browser_is_answered_alike_by_both_servers` (which now sends a corrected form to each), `the_built_server_answers_every_request_as_corvid_serve_does` and `every_app_has_an_icon_from_both_servers`.
- **`corvid-driver`** `action_forms` (the reserved name) and the error reference, regenerated.
- `cargo check --workspace --tests`.

## What was not tested

- **No screen reader was run.** None is on the build machine. What stands in for one: the accessible names, descriptions and roles Chromium computes, and that the live region is on the page, empty, before its words arrive. Whether NVDA, JAWS or VoiceOver say "Add to inventory: done." is not known from this.
- **The browser check drives `corvid serve` only.** A built server draws these pages from the same runtime functions and sends the same page script, and the tests that compare the two servers pass, but no browser was driven against a built server.
- **Chromium only.** Not Firefox, not Safari, not a real phone: 375 px is a window's width in a desktop browser.
- **The rest of the workspace's tests** were not run here; CI runs them (the pull request is labelled `full-ci`).
- **Each commit on its own.** The whole branch was built and tested; the commits were cut from it afterwards and not built one by one.
