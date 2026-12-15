### A card's edge is clear

**Why.** The owner, on the board film: the cards' borders are not clear. A card was white on a page that is almost white, held apart only by a shadow of three to four percent black.

**What this change does.** In Corvid's built-in look a card (a `ui.section` inside another) has a hairline edge as well as its shadow: nine percent black in light mode, twelve percent white in dark, a little stronger when the card is pointed at. It is part of the card's shadow, so nothing moves and no layout changes. Every page that uses cards gets it, not only the board.

**Decision.** An edge, not a darker page or a heavier shadow: a hairline reads at any size and on any screen, and a heavier shadow makes a board of many cards look busy. The selected card keeps its darker ring, which still stands apart.

**Tested.** The look's test, the demo recording and the comparison harness scripted (6 of 6) pass. Looked at in a rough pass of the film at full size.

**Not tested.** Dark mode was changed by the same rule and not looked at.
