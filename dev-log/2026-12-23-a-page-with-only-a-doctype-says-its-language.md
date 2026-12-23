# A page with only a doctype says its language

Readiness item 307. Follows #1201 (`docs/proposals/a-part-of-a-page-is-sent-as-a-page.md`, whose out-of-scope note now records this).

## What was built

- **`corvid_runtime::page_part::with_the_tags_it_left_out`** (new): a whole page that leaves out its `<html>`, `<head>` or `</head>` tag, as HTML allows, has each written where a browser reads the element as beginning or ending:
  - `<html>` after the doctype and the white space and comments that follow it (a comment there stays outside `<html>`, where a browser puts it). A page with an `<html>` start tag anywhere is never given a second one; one that comes later already gives the page its attributes.
  - With no `</head>` in the page, the head ends at the first thing a head cannot hold: text, or an element other than `base`, `basefont`, `bgsound`, `link`, `meta`, `title`, `style`, `script`, `noscript`, `noframes` and `template`, whose contents (to their end tag) are passed over. `</head>` is written there, and `<head>` at the head's start unless the page has its own `<head>` right after `<html>`.
- **`page_part::as_a_whole_page`** calls it for every whole page, then the steps that already finish every page write the language (`page_language::with_language`), the icon and the look. Both servers reach it through `page_look::with_the_look_it_declares`; there is no second copy.
- A whole page is finished whether or not a script fetched it, as a whole page with every tag already was.

## Decisions as built

- **Write the implied tags, not a special case for the language.** Writing `<html>`, `<head>` and `</head>` where a browser's reading puts those elements gives the same document to a browser, and the existing steps (language on `<html>`, look and icon before `</head>`) then reach the page unchanged. A rule that wrote only `<html lang>` would leave the look out, and a second place that knows where a head ends.
- **Every whole page, not only one that begins with a doctype.** `<head>…</head><p>…` and `<p>…</p><BODY>` are whole pages with no `<html>` too, and `<!doctype html><html><body>…` has no head for the look; the same function serves all of them.
- **A page that says its own language keeps it**, and a page with its own styling keeps it: those steps are unchanged.
- **Stability.** The page a browser builds is the same; what changes is that such a page now says the server's `page language` and gets Corvid's look when it has no styling of its own. This joins the change of meaning #1201 made (approved by the owner for 0.2.7); its release note (`docs/releases/next-a-part-of-a-page-is-sent-as-a-page.md`) and the book (`19-browser-views.md`, "A part of a page") now say so.

## The three tiers

- **Interface.** A page written by hand with only a doctype says its language and has the look, like every other page a server sends.
- **Backend.** One function, called by both servers.
- **AI.** Unchanged: an assistant using declared actions gets typed data.

## Found on the way

- **Fixed (own commit):** `is_part_of_a_page` cut the first nine bytes of the document to look for a doctype, which panicked when the ninth byte fell inside a letter (a route returning `"ééééé"`), and read a byte order mark before a doctype as text, so such a whole page was wrapped as a part. Held by `a_page_that_begins_with_a_byte_order_mark_or_a_wide_letter_is_read_safely`, seen failing on both counts first.
- **Filed as 315:** the tag finder the page steps share reads tags inside a script's text (`lang` can be written into a script's string), and the look and icon steps read `</head>` and `<style` in lower case only.

## Tested

- **Seen failing first.** The two new `page_part` unit tests failed before the function existed (`<!doctype html><title>Shop</title><p>Open</p>` came back as written). With the call to `with_the_tags_it_left_out` taken out and the tests kept, `a_part_of_a_page_is_sent_as_a_page_on_both_servers` failed on `/doctype` (sent without `<html lang="fr">` or the look); with it back, it passes.
- corvid-runtime library tests matching `page_` (`page_part`, `page_look`, `page_language`, `page_icon`, `page_forms`, `page_scripts`, `page_answer`): 40 passed, 3 of them new.
- `a_part_of_a_page_is_sent_as_a_page_on_both_servers`, with the new `/doctype` and `/no-head` routes, each asked four ways a page is opened and four ways a part is fetched, compared as whole bodies from `corvid serve` and a built server: passed. `a_servers_pages_say_their_language_on_both_servers`: 2 passed.
- `cargo check --workspace`: clean.
- `cargo run -q -p corvid-cli -- verify --corpus tests/corpus`: every program agrees except the deliberate `tests/corpus/should_fail/tier_disagree.cor`, which diverges as it should.

## Not tested

- The rest of the workspace's tests; CI runs them (`full-ci`). A test elsewhere that compares a whole page with no head, written by a program, would now see the head and the look; a search of the tests' `-> html` routes found none.
- The accessibility walk in a browser on a doctype-only page; the page's tags were compared as text, not as a browser builds them.
