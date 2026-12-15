### Keep the look, change a colour

**Why.** Market readiness item 140, the first of the seven limits the owner asked to remove before private testing. A page with any CSS of its own is left alone by Corvid's stylesheet, so a developer who wanted their colour on a button gave up the whole look to get it.

**What this change does.**
- `std:ui` gains `ui.accent(colour)`, `ui.corners(pixels)` and `ui.typeface(family)`. Each keeps the look and changes one named value of it.
- The stylesheet draws what is solid (the one solid button, a mark, the selected card) from `--solid` and `--on-solid`, which are the page's ink until an accent is given. Links, the focus ring, corners and the typeface were already drawn from values.
- `corvid serve` reads the values a page names, checks them, and adds them after the stylesheet. The text on an accent is white or near-black by the colour's luminance, so a pale brand colour still reads.
- A value that cannot be used (`"purple-ish"`, 400 pixels, a typeface name with CSS in it) is refused by name with a `500`. The page is not sent with the default in its place.

**Decisions.** In the proposal: named values and not CSS on top of the look; three pieces and not one with three positions; hex colours only, so the text on them can be worked out. A `look:` block for the whole program is where this should end up and is filed with item 140; these three set the same values and do not get in its way.

**Using all three tiers.** The server checks the look on the page it is about to send; the page gets the colour on links, buttons, selection and focus in light and dark with readable text; nothing here is shown to an assistant.

**Tested.** A new serve test: a page that names nothing is unchanged; one that names all three keeps the stylesheet and gets exactly its values; a pale accent gets dark text; the stylesheet draws from each value; three bad values are refused by name and no page is sent. The look's existing test passes. The book's new example is compiled by the book test. Looked at on the board with a violet accent.

**Not tested.** Dark mode with an accent was not looked at. The typeface is named and not loaded: a reader without it sees the look's own.
