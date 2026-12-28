# Generated pages on a phone, and with a screen reader

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

The pages Corvid writes for you work at a phone's width and say more to a screen reader. You write nothing for any of it: `ui.table`, `button_for` and `form_for` are called as before.

- **A wide table scrolls in its own box.** `ui.table` and `ui.table_with_row_headers` draw the table inside a region named by its caption. A table wider than the window scrolls inside the region; the page does not scroll sideways. The region is in the keyboard's order and the arrow keys scroll it.
- **Every page says its viewport.** The approvals pages, the development sign-in, a refused form, a failure page and the page that says where a request stands had no `<meta name="viewport">`, so a phone drew them as a desk's page made small. They are now written by one function, which writes it.
- **A button looks like a button.** In Corvid's look a button was text until the pointer was on it, so Approve and Deny on the approvals page, and a `button_for` button in a table, read as plain words. A button is now a filled shape with its words in ink. The controls of a card in `ui.card_columns` stay as they were.
- **A row's button is named for its row.** With `button_for(give_away, item.id, "Ask to give away")` in every row of a table, each button's name for a screen reader is its words and then its row: "Ask to give away Lamp". The words drawn do not change.
- **A sent form says so.** After a form made by `form_for` or `button_for` is sent and accepted, the page it returns to says "Add to inventory: done." (the button's words) in a live region, and focus returns to the control the form was sent from. Every page with Corvid's look has that region, empty until there is something to say.
- **A refusal clears as it is corrected.** On a refused form, a field that is edited loses its mark, its sentence and its line in the list at the top, and the heading counts what is left.
- **A corrected form goes back to its page.** A form that was refused, corrected and then accepted sent the browser to the action's own address, which answered `405 Method Not Allowed` although the action had run. It now returns to the page the form was first on.

`corvid serve` and a built server draw all of these from the same code.

## What to change

- **`corvid_back` is a reserved name**, as `corvid_csrf` and `corvid_form` are: a form drawn again after a refusal carries the page it came from in a hidden field of that name. An action input or a form record's field named `corvid_back` is the error `E0716`; rename it.
- **A test that compares a page's HTML byte for byte** will see: a `div` around each table, `id` and `aria-labelledby` on a row's first cell and its buttons, one empty `<p aria-live="polite" data-corvid-notice>` first in `main`, and `#corvid-done` at the end of the address a sent form returns to (`303`, `Location: /page#corvid-done`). The page script removes the fragment from the address bar.

## What did not change

A page with its own styling is sent no live region and no stylesheet, as before; its row buttons are still named for their rows. With no script a sent form's page loads again as it always did, and a refused form keeps its marks until it is sent again. The refused form's page is still the form alone, not the page it was on.
