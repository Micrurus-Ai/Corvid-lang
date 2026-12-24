# The steps that finish a page read its tags as a browser does

Market readiness item 315, found with #1222.

## What was wrong

The steps that finish every page a server sends (a part made whole, the language on `<html>`, the icon and the look before `</head>`, the forms script before `</body>`) each looked for tags in their own way, and none of them as a browser does.

- A tag inside a script's text was read as the page's own. On `<!doctype html><script>let s = "<html>"</script>…`, both servers wrote `lang="fr"` into the script's string, which broke the page's JavaScript.
- The icon and the look looked for `</head>` and `<style` in lower case only. A page that wrote `</HEAD>` got neither, and one that wrote `<STYLE>` got Corvid's look on top of its own.
- A comment that held `</head>` took the icon and the look; a `title` that read `a <style> b` kept the look off; a script that held `rel="icon"` kept the icon off.

## What changed

One scanner, `crates/corvid-runtime/src/page_tags.rs`, reads a page's tags for every step, and both servers finish pages through those steps. It:

- skips the text of `script`, `style`, `textarea`, `title`, `xmp`, `iframe`, `noembed` and `noframes` up to their own end tag, in any case, and treats `plaintext` as holding the rest of the page;
- skips comments (with `<!-->` and `<!--->` read as empty ones), doctypes, and `<?…>`, `<!…>` and `</1>` that a browser reads as comments;
- reads a tag's name in any case, up to white space, `/` or `>`, so `<header>` is not `<head>`;
- drops a tag that never ends, as a browser does.

The attribute reader that told whether `<html>` names a `lang` moved there too, and now also reads a `link`'s `rel` word by word: the icon and the look ask it whether the page links an `icon` or a `stylesheet`, instead of searching the whole page's text.

`page_part`, `page_language`, `page_look`, `page_icon` and `page_forms` call it; the hand-written searches each had are gone. `with_the_tags_it_left_out` already skipped a head's script and style text for its own search; that skipping is now the scanner's, so it is done once.

## Decisions

- **The scanner follows the HTML reading rules' list of text-only elements**, not only the four the item named, so `<iframe>` or `<noframes>` text is not read as tags either. `noscript` is left out: a browser reads it as text only with scripts on, and its contents are markup otherwise.
- **The escapes inside a script (`<!--<script>`) are not followed.** A script that writes `<!--<script>` and then `</script>` inside a string is rare, and a browser's handling of it is its own. It is under "Not tested", and proposed for the readiness list in this change's pull request.

## Tested

All on Linux (WSL).

- `cargo test -p corvid-runtime --lib page_`: 47 passed. That is the scanner's own five tests, a new `</BODY>` case in the forms script's test, and two new tests on the finished page (a tag inside a script, a style, a comment or a title; `</HEAD>`, `<STYLE>`, `</SCRIPT>`, `REL="Stylesheet"`). The two page tests failed before the change and pass after.
- `a_part_of_a_page_is_sent_as_a_page_on_both_servers`: two new routes, a page whose script holds `<html><style></head>` and a page in capitals, on `corvid serve` and a built server. It failed before: both servers wrote `lang="fr"` and the icon into the script's string. It passes after.
- `a_servers_pages_say_their_language_on_both_servers` (2 passed) and `pages_look_good_by_default` (2 passed).
- `cargo check --workspace`.

## Not tested

- A browser: the expected pages are written from the HTML reading rules, not from a browser's reading.
- macOS and Windows until this change's own CI run.
- The escapes inside a script's text, above.
- The forms script's `</BODY>` case is a unit test only, not run on the two servers.
- The rest of the runtime's and the command line's tests: CI runs them.
