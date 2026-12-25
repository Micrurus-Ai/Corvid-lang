# The page scanner follows a script's escaped text

Market readiness item 389, found with 315 (#1294).

## What was wrong

The one scanner that reads a page's tags for every step that finishes a page (`crates/corvid-runtime/src/page_tags.rs`) ended a script at its first `</script>`. A browser does not always: HTML gives a script's text escapes of its own. After `<!--`, the text is "escaped" and `</script>` still ends it; but after `<!--<script>`, it is "double escaped", and the next `</script>` only returns it to escaped, so the script runs on to the `</script>` after that.

So on `<script>let s = "<!--<script>"; let t = "</script><html></head>";</script>`, which is one script to a browser, the scanner read the script as ending inside the string, and then read the `<html>` and `</head>` after it as the page's own. Both servers would have written `lang` on that `<html>` and put the icon and the look before that `</head>`, inside the script's string, changing what the script does.

## What changed

`page_tags::script_end` reads a script's text through the script data states of the HTML tokenizer (WHATWG HTML, "Tokenization": script data through script data double escape end): escape start and escape start dash, escaped, escaped dash and dash dash, the escaped less-than and end tag states, double escape start, double escaped and its dash, dash dash and less-than states, and double escape end. It decides on ASCII only, so it reads a byte at a time; each of the spec's less-than, end tag and escape start states is read as the run of bytes it consumes, which gives the same states as reading them one by one.

The other text-only elements (`style`, `textarea`, `title` and the rest) keep the reader they had: their text has no escapes, and their first end tag ends them. The test for "white space, `/` or `>` after a tag's name" is now one function both readers use.

The scanner is in `corvid-runtime`, and both `corvid serve` and a built server finish a page through it, so the fix reaches both with no change to either server.

## Decisions

- **Match the browser exactly, in both directions.** The scanner must not end a script that a browser still reads as script (the safety direction: a step would then write into the script), and must not run a script on past where a browser ends it (a step would then miss the page's own `</head>`). Following the tokenizer's states gives both; a looser rule, such as "a script with `<!--` in it runs to the last `</script>`", would be wrong on `<script><!-- </script>`, which a browser ends at the first.
- **One implementation.** No other scanner of a page's tags exists in Rust, in the servers' page scripts or in `scripts/`; the RAG loader's HTML reading is a separate concern (text for search) and is not used to change a page.
- **Out of scope:** a `script` inside SVG or MathML is read by other rules (foreign content), and `noscript` is read as text only with scripts on. Neither changes here.

## Tested

All on Linux (WSL).

- `cargo test -p corvid-runtime --lib -- page_`: 49 passed. New: `page_tags::tests::a_script_ends_where_a_browser_ends_it_through_its_escaped_text`, a table of 23 pages from the tokenizer's states (each says where the script ends, or that it holds the rest of the page), and `page_look::tests::a_tag_inside_a_scripts_escaped_text_is_never_read_as_the_pages_own`, a whole page finished with a script that holds `<!--<script>` in a string. With scripts sent back to the old reader, both failed; with the fix, both pass.
- `a_part_of_a_page_is_sent_as_a_page_on_both_servers` has a new route, `/escaped-script`, whose script holds `<!--<script>` and then `</script><html><style></head>` in its strings, compared as whole bodies from `corvid serve` and a built server. It runs in CI; it was not run locally.

## Not tested

- A browser: the expected ends follow the specification's states and were not checked in a browser.
- The two-server test locally (CI runs it), and macOS and Windows until CI runs.
