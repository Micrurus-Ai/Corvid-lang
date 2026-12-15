# Keep the look, change a colour

**Status:** decided 2026-12-15, built with this proposal. Market readiness item 140; the first of the seven limits the owner asked to remove before private testing (launch plan, step 5a).

## The problem

A page served by Corvid has a look unless it brings its own ([pages look good by default](pages-look-good-by-default.md)). "Its own" is any `style` element or linked stylesheet: the moment a page has one, Corvid's stylesheet is left out and the page is exactly what its author wrote.

That is right for an author who wants to design the page. It is a cliff for one who wants their own colour on the button. They add four lines of CSS and lose the cards, the forms, the type and dark mode. Nearly every team wants its colour on the first day.

## The design

Three small pieces in `std:ui`. Each keeps the look and changes one named value of it:

```corvid-fragment
parts = [ui.accent("#7c3aed"), ui.corners(6), ui.typeface("Georgia"), ui.h1("Project board"), board]
return ui.page_in_language("en", "Project board", parts)
```

- **`ui.accent(colour)`**: links, the solid button, the card that is selected and the focus ring take this colour. A hex colour, `#7c3aed` or `#73e`. The text on the solid button is white or near-black, whichever reads better on the colour; Corvid works that out.
- **`ui.corners(pixels)`**: the roundness of cards, fields and buttons, 0 to 32.
- **`ui.typeface(family)`**: the page's typeface, by name, with the look's own stack behind it for a reader who does not have it.

Each draws nothing. It can sit anywhere in the page; an application that builds its pages through one function of its own says it once.

**A value that cannot be used is refused, loudly.** `ui.accent("purple-ish")` is not degraded to the default: the page is answered `500` with a sentence naming the value and what one looks like. A look is declared, never guessed.

**Without them nothing changes.** The solid button and the selection stay in the page's ink, as they are today; only links have a colour.

## How it travels

The three pieces write a hidden mark into the page. `corvid serve`, which already adds the stylesheet to a page with no styling of its own, reads the marks, checks them, and adds the few values after the stylesheet. The stylesheet draws from those values wherever it drew from fixed ones.

## Alternatives considered

- **A `look:` block in the language** (colours, radius and typeface declared once for the program). It is where this should end up, since the compiler could then check a colour before anything runs and every page would share it without the author passing it along. It is grammar, shared with the browser side, and a larger slice. These three pieces do not get in its way: a `look:` block would set the same values.
- **Let a page add CSS on top of the look.** That hands the author the stylesheet's internals as an interface: every class of thing Corvid draws would become something a page may have overridden. Named values are a promise that can be kept.
- **One `ui.look(accent, corners, typeface)`.** Three positional values nobody can read at the call, and all three required to change one.
- **Accept any CSS colour** (`rebeccapurple`, `rgb(...)`). The text colour on a solid button has to be worked out from the colour; a hex colour is what a team's brand guide gives, and it can be checked exactly.

## Using all three tiers

- **Backend:** the server checks the values on the page it is about to send, so a bad one never reaches a reader as a half-styled page.
- **Frontend:** the author gets their colour on links, buttons, selection and focus in light and dark mode, with readable text on it, from one line.
- **AI:** nothing here is shown to an assistant; a page's look is not part of what a screen declares.

## Narrowed for now

- A look is per page, passed by the author. One declaration for the whole program is the `look:` block above; filed with item 140.
- One accent for light and dark mode alike.
- Under `corvid serve`. A built server does not serve Corvid's look yet.

## Non-scope

- Spacing, type size and density.
- A dark-mode accent of its own.
