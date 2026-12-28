# A long word does not scroll a page sideways

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

A page with Corvid's look is never wider than its window because of its text. A word too long for its line (a file's path, an address, a token, an id) is wrapped where it is drawn, on a phone and on a desk. Before, such a word ran past the edge and the whole page scrolled sideways: the development sign-in page did, wherever the file it keeps its users in has a long path, as it does in a macOS temporary folder.

You write nothing for it. It holds for text in a heading, a paragraph, `code`, a link, a list, a card, `ui.row`, `ui.stack` and `ui.grid`, a field's label, the sentence under a refused field, a button, a tag, a mark, a side panel and the activity history.

- **A table keeps its words whole.** A table from `ui.table` scrolls inside its own region, as before, and may be as wide as its words need; the page does not scroll.
- **What a field holds never widened the page** and still does not: a field has its own width, and a long value scrolls inside it.
- **`pre` scrolls in its own box**, as before.

- **A refused field of a one-field form keeps its room.** A form of one field (`form_for` with a single input) is drawn as the field with its button at its end. Drawn again after a refusal, its sentence was in the same row and took the field's room: on a phone the field was 47 px wide with the sentence over it. The sentence is now under the field and its button, on a line of its own.

`corvid serve` and a built server send the same stylesheet, so both draw this alike.

## What to change

Nothing. A page of ordinary words is drawn exactly as before, apart from the refused one-field form above: the change is seen only where a word did not fit, which is where the page scrolled sideways.

## What did not change

A page with its own styling (`ui.styled_page`, a `style` element, or a linked stylesheet) is sent no stylesheet from Corvid, and is exactly what you wrote. A table written by hand as a bare `<table>`, outside `ui.table`, has no region to scroll in and can still be wider than a phone.
