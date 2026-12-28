# A long word does not scroll a generated page sideways

Readiness item 756. On a phone, a word longer than the window made a page with Corvid's look wider than the window, so the whole page scrolled sideways. The development sign-in page showed it on macOS: it names the file its users are kept in, and a temporary folder's path there is one long word. Linux paths in CI are short, so CI passed.

## What changed

The fix is in the look, `crates/corvid-runtime/src/page-look.css`, which `corvid serve` and a built server both send. Nothing is patched on the sign-in page.

- `body { overflow-wrap: break-word }`: a word that cannot fit a line by itself is broken to fit. It is inherited, so it reaches every element, `code` in a sentence included.
- `* { min-width: 0 }`: a box in a row or a grid is by default at least as wide as its longest word, and `break-word` does not change that, so `ui.row`, a card in `ui.card_columns`, a group of choices and the activity history still ran past the page. With no least width the box is as wide as its place, and the word wraps.
- `max-width: 100%` on a button, a mark, a tag, a legend, a form that is only a button, and the children of a form with fields (the sentence under a field): each of these is as wide as its words, so it needs to be told it is no wider than what it is in.
- `label { grid-template-columns: minmax(0, 1fr) }`: a label's words are a part of a grid with no element of their own, so the column is told it may be narrower than the longest word; otherwise a long label widened the field under it.
- A checkbox's or a radio button's label is a row whose words have no element of their own, so that one label takes `overflow-wrap: anywhere`.
- A tag kept its words on one line with `white-space: nowrap`. It is now `width: max-content; max-width: 100%`: one line as before, and it wraps only when it is longer than what it is in.

## Decisions

**`break-word`, not `anywhere`, on the page.** `anywhere` would be one line in place of all of the above, because it also makes a box's least width one letter. That is what rules it out: a table's cells would then break ordinary words between letters to fit a phone, where a table is meant to keep its words and scroll in its own region. The look's check holds this: a table of ordinary words is laid out exactly as it is with no wrapping rule at all.

**A long word in a table's cell stays whole.** The table scrolls in its region and the page does not. What is held is the page's width.

**`min-width: 0` on every element, not on a list of them.** The children of `ui.row` are whatever a program puts there, and `ui.row` is written with a `style` attribute, so the look has no selector for them. A list was tried first (cards, the activity history, a group of choices) and left `ui.row` out. The rule changes how a box is drawn only where it would otherwise be wider than its place.

**What a field holds was never the fault.** A field has its own width and scrolls a long value inside it. `pre` scrolls in its own box. Both are held by the new checks and needed no change.

## Found on the way

**A refused field of a one-field form lost its room.** A form of one field is the field with its button at its end, in one row. Drawn again after a refusal, the field's sentence was a third thing in that row: at 375 px the field was 47 px wide and the sentence was drawn over it, with an ordinary sentence. The sentence now goes under the field and its button. Fixed in a commit of its own, with its own check.

**The look's own browser check ran in no workflow** but the one a person starts by hand, so a change to the stylesheet was held by nothing on a pull request. `scripts/verify_page_look.py` needs no Corvid binary; it now runs in CI beside the phone check.

**Reported, not fixed here:**

- A table written by hand as a bare `<table>`, outside `ui.table`, has no region to scroll in, and a long word in it still makes the page wider than a phone. Breaking its words between letters would crush an ordinary wide table, so it is left and said in the release notes.
- Once, the built server did not start listening within the phone check's 60 seconds, and twice more by hand within 25 and 6 seconds, printing nothing. Eight later starts of the same server took 2 to 3 seconds each. Not explained.

## Tested

In Chromium (headless, Playwright 1.66) on Linux under WSL, with `corvid` and the runtime library built from this branch.

- `scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py`, on `corvid serve` and on a built server, at 375 px and 1280 px. The servers' state is now kept in a folder whose name is 121 characters with no space, so the sign-in page shows a long path on Linux too, and a new page shows a 200-character word in a heading, a paragraph, `code`, a link, a table's cell, a card, a row and a refused form's sentence.
  - Before the fix: 20 of 126 checks failed, the same ten on each server. The sign-in page was 1354 px wide at 375 px on `corvid serve` and 1350 px on the built server; the page of long words 3341 px on both; the refused form 1907 px on both. At 1280 px they were 1464 and 1460, 4218, and 2017 px.
  - After: all 130 checks pass on both servers (the 126, and one at each width on each server for the refused field of a one-field form), and each of those pages is 375 px wide at 375 px and 1280 px wide at 1280 px. The table's region is 339 px showing 1881 px of table.
  - The served check of the refused one-field form was added with its fix and was not run on a server without it; the look's own check below was, and failed.
- `scripts/verify_page_look.py`, which now draws the long word in 33 shapes the look styles, at 320, 375 and 1280 px. Against the stylesheet on `main`: 30 of the 33 are wider than the window at each width (all but `pre`, a table's cell and what a field holds), and the refused one-field form fails. Against this branch: passes.
- A page of ordinary words is drawn the same: the look's own sample page and a second page of tables, tags, rows, cards, a side panel and forms were drawn with the old stylesheet and the new at 320, 375, 768 and 1280 px, and every element's box and every pixel was the same. This comparison was run by hand and is not a check in the repository.
- `cargo test -p corvid-cli --test pages_look_good_by_default --test keep_the_look_change_a_colour`, and `corvid-runtime`'s `page_look` and `sign_in` unit tests.
- The other browser checks of pages with the look, with the same `corvid`: `verify_project_board.py`, `verify_refused_form_in_a_browser.py`, `verify_form_check_says_the_rules_words.py`, `verify_live_page_optional_fields.py`, `verify_dev_sign_in_page.py` and `verify_trip_calendar.py` all pass.
- `verify_storefront.py` did not run: it stops before a page is drawn, because the program it writes has no `traces:` line (`E0723`). It runs in no workflow and has fallen behind the language. Reported, not fixed here.

## Not tested

- macOS, where the fault was found: the check there is the native session's. The long folder name makes the same fault on Linux.
- Safari and Firefox. `overflow-wrap`, `min-width` and `max-content` are long supported by both, but no page was drawn in either.
- A real phone. A 375 px window in a desk's browser stands in for one.
- A screen reader. Nothing here changes what one is told.
