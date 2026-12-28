# A long word does not scroll a page sideways

A page with Corvid's look is never wider than its window because of its text. A word too long for its line, such as a file's path, an address, a token or an id, is wrapped where it is drawn: in a heading, a paragraph, `code`, a link, a list, a card, `ui.row`, `ui.stack`, `ui.grid`, a field's label, the sentence under a refused field, a button, a tag and a side panel. You write nothing for it, and `corvid serve` and a built server draw it alike.

A table from `ui.table` keeps its words whole and scrolls inside its own region, as before. `pre` scrolls in its own box, and a field scrolls what it holds. A page of ordinary words is drawn exactly as it was.

The development sign-in page was the page that showed it: it names the file its users are kept in, and where that file's path is long (a macOS temporary folder) the page was wider than a phone.

One limit: a table written by hand as a bare `<table>`, outside `ui.table`, has no region to scroll in, so a long word in it can still make the page wider than a phone. Use `ui.table`.
