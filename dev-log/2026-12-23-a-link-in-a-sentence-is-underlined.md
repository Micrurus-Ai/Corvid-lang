# A link in a sentence is underlined

Readiness item 309, issue #1210.

**What was wrong.** Corvid's look (`crates/corvid-runtime/src/page-look.css`) wrote `a { text-decoration: none }` and underlined a link only under the pointer. A link in a sentence was told from the words around it by its colour alone (WCAG 1.4.1), and axe's `link-in-text-block` rule flags it. The accent, `#0066cc` in light and `#2997ff` in dark, is under 3:1 against the page's text in both, so colour was not enough even for a person who sees it.

**What.** Every link is underlined, 1px or a sixteenth of the type, whichever is thicker, set .2em below the text so it clears the letters' tails; under the pointer the line is twice as thick. A link in a `nav` (`ui.navigation`) has no line until the pointer is on it, because what it is, is plain from where it is. Underlining is the default and the navigation is the one exception, so a program's own link in its own sentence is underlined with nothing written. The line takes the link's colour, so it follows the accent and `ui.accent` in light and dark. Focus is still shown by the outline from `:focus-visible`.

Which links were looked at: the links Corvid's own pages write (`browser_answers.rs`, `approval_pages.rs`) are all in a `p` or an `li`, so they are now underlined. `std:ui` writes links only through `ui.link` and `ui.link_with_content`, and `ui.navigation` is its one container for links that stand alone. No page script writes a link. No `[data-corvid-*]` control is a link.

**Alternatives.** Underlining only links inside `p, li, td, label` and leaving the rest bare: a link a program places some other way, in a `div` or a `dd`, would be missed, and the rule would have to know every container. Raising the accent's contrast against the text to 3:1, which axe also accepts: it would darken the accent against the page and still leaves the link told apart by colour, which a person who does not see colour cannot use.

**Tested.**

- `scripts/verify_page_look.py` now draws a link in a sentence and a link in a navigation, and holds that the first is underlined and the second is not, in light and dark. Run with Chromium against main's stylesheet it failed with "light: a link in a sentence is not underlined, so only its colour tells it from the words around it" and the same for dark; against the new stylesheet it passes, with the contrast and focus checks it already made.
- The accessibility walk (`scripts/accessibility_walk.py`, axe in Chromium, light and dark), with `corvid` built from main and from this branch. No example in `examples/` has a link inside a sentence, so two small programs were written for the check and not kept: a trail guide in English with a link in a paragraph, in a list item and in a table cell, and a navigation of two links; and a recipe page with `page language: "fr"` and a link in `<p>Bienvenue. Lisez <a>la recette</a> avant de commencer.</p>`, the shape item 309 was found on.
  - Before: `link-in-text-block` (serious) on all four of their pages, in light and dark. After: nothing on any of them.
  - The starter board (`corvid new board`, served with `--dev-sign-in`, its sign-in page and its board): nothing before, nothing after.
  - `--every-example`, 46 pages: the same findings before and after, and none of them about links: focus reported not shown on the booking example's `calendar-date` and `calendar-month`, which #982 found to be the walk reading the outer element of a component that draws focus inside itself (filed as item 311), and the palette example not started, as the walk's opening comment says of an example that needs a package set up first.

**Filed.** Item 311: the walk reports focus not shown on a component that draws focus inside its shadow root.

**Not tested.** Firefox and Safari, which draw `text-underline-offset` and `text-decoration-thickness` too but were not run. A screen reader, which this does not change. Corvid's own pages (sign in, refused, approvals) were not walked: the walk skips `/auth/` and `/__` addresses. A built server serves the same stylesheet from the same constant (`corvid_runtime::page_look::LOOK_CSS`), so it is not walked separately.
