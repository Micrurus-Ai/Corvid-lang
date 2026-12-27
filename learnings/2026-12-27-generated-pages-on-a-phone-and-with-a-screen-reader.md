# Generated pages on a phone, and with a screen reader

The pages Corvid writes for you now work at a phone's width and tell a screen reader more. Nothing in your program changes: `ui.table`, `button_for` and `form_for` are called as before.

## What you get

**A wide table scrolls in its own box.** `ui.table("What we own", columns, rows)` with many columns used to make the whole page scroll sideways on a phone, with its last column cut off. The table now sits in a region named by its caption, and scrolls inside it. Tab reaches the region and the arrow keys scroll it.

**A button in each row has its own name.**

```corvid
cells.append(View(button_for(give_away, item.id, "Ask to give away")))
```

Every row draws "Ask to give away". A screen reader now says "Ask to give away Lamp", "Ask to give away Television": the button's words, then the row's header cell (`ui.table_with_row_headers`) or its first cell. So put what names the row in the first column.

**A sent form says so.** After a form from `form_for` or a button from `button_for` is sent and accepted, the page says "Add to inventory: done." (the words on your button) where a screen reader reads it out, and focus goes back to the field or button the form was sent from. Press a row's button and focus stays on that row's button; when the row is gone, it is on the button of the row that took its place.

**A refused form clears as you fix it.** A field that was refused loses its mark and its sentence as soon as you change what it holds, and the heading counts what is left: "two things to fix", "one thing to fix", then only the form's name.

**A corrected form goes back to its page.** Before, a form that was refused, corrected and accepted left you on "405 Method Not Allowed", although it had been saved.

**Every page fits a phone.** The approvals page, the development sign-in, a refused form and every failure page say their viewport, as your own pages do.

**A button looks like a button.** In Corvid's look a button is a filled shape, so Approve and Deny, and a button in a table, are not mistaken for text.

## What to know

- The page script does the notice, the focus and the clearing. With no script the page loads again as before and a refused form keeps its marks until it is sent.
- After a sent form, the address is `/page#corvid-done` for a moment; the script removes it. It holds nothing anyone typed.
- `corvid_back` is now a reserved name, like `corvid_csrf` and `corvid_form`. An action input with that name is error `E0716`.
- A page with its own stylesheet gets no live region in its markup and no change of look. Its row buttons are still named for their rows.
- A test that compares generated HTML byte for byte will see a `div` around each table, ids on a row's first cell and buttons, and an empty `<p aria-live="polite" data-corvid-notice>` first in `main`.

## Not built yet

- A refused form drawn in the page it was on. Its page is still the form and "Back".
- A row's button named for its row in a part of a page a script fetched, and in a list (`ui.list_item`).
- The words the page script says ("done") and the pages Corvid writes itself are English whatever your `page language:` is.

Checked in Chromium by `scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py`, at 375 px and 1280 px. No screen reader was run: the browser's accessibility tree stands in for one.
