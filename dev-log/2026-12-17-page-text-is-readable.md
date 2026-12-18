# The text and focus of Corvid's own look can be seen

2026-12-17. AGENTS.md promises that the built-in look keeps text at readable contrast in light and dark, and shows where focus is. Nothing measured it, and it did neither.

## Found

- **Small text was too faint.** Table headings, captions, footers, a card's line of detail and its buttons were at 2.5:1 in light and 3.6 to 3.9:1 in dark. Placeholders were at 2.3:1. The grey tag was at 4.39:1. The promise is 4.5:1.
- **A focused field had no outline,** only a ring of 16% black, which is hard to see and which high-contrast mode removes.

## Changed

- `page-look.css`: the two grey text colours are darker in light and lighter in dark, and still two steps apart. A focused field has the 2 px ink outline every other control has. A page's `ui.accent` no longer tints that ring, so a pale accent cannot hide it.
- `scripts/verify_page_look.py` measures both in a browser. It needs no Corvid binary.

Considered and left: changing only the places that failed. The two colours are used for text everywhere, so the next use of the faint one would have failed again.

## Tested

- `python scripts/verify_page_look.py`: 23 problems before the change, none after, in Chromium and in Edge, light and dark. Pictures from before and after were compared by eye.

## Not tested

- The Rust tests, and a page from `corvid serve` or a built server. This machine cannot build Corvid yet. Both servers send this one stylesheet, and CI runs the tests that read it.
- Nothing runs the new check automatically yet. The browser workflow can be started by hand with the suite `page_look`.
- Contrast with an author's own `ui.accent` for links, which Corvid does not check.
