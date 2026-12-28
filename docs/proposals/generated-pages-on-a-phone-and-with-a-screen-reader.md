# Generated pages on a phone, and with a screen reader

**Status:** decided and built 2026-12-27. Market readiness items 705 and 707, and the viewport line of 234.

## The problem

A tester built a home inventory and opened it in a real browser, at a desk's width and at 375 px, and tabbed through it. The pages work. Eight things about them do not hold what [`AGENTS.md`](../../AGENTS.md) promises of a page Corvid writes ("Accessible by default"):

1. At 375 px the page scrolls sideways. A `ui.table` with seven columns is wider than the window, has no box of its own to scroll in, and its last column is cut off.
2. `/__approvals`, `/auth/dev`, the refused form and every failure page have no `<meta name="viewport">`, so a phone draws them as a desk's page made small.
3. Approve and Deny are buttons, and look like two words.
4. Every row's `button_for` button has the same name. A screen reader's list of buttons says "Ask to give away" five times.
5. No page has a live region. After a form is sent and accepted the page loads again with nothing said and focus on `body`.
6. On a refused form, a field that has been corrected keeps its mark and its sentence until the form is sent again. When the browser's own check then stops the send, the page says fields are wrong that are right.
7. The refused form's page shows the form and "Back", not the page the form was on.
8. The redrawn `<select>` has no `required`.

## What each tier gives the others

- **The backend knows** whether a send succeeded, which action a form posts to, and which fields it refused. The page is told all three by the server and decides none of it for itself.
- **The interface gives for free**: the scrolling region around a table, each row's button named for its row, the notice after a send, and a refusal that clears as it is corrected. A developer writes `ui.table`, `button_for` and `form_for` exactly as before.
- **An assistant** reads the same page. A button named "Ask to give away Lamp" is one an assistant that reads the accessibility tree can tell from its neighbours, as a person using a screen reader can. Nothing new is exposed: the names are made from what the row already shows.

## The design

### 1. A wide table scrolls in its own region

`ui.table` and `ui.table_with_row_headers` draw the table inside

```html
<div role="region" aria-label="What we own" tabindex="0" data-corvid-table>
  <table><caption>What we own</caption>…</table>
</div>
```

and the look gives the region `overflow-x: auto`. The page itself never grows wider than the window; the table scrolls inside the region. The region is in the keyboard's order so a keyboard can scroll it (arrow keys), and it has a name so a screen reader says what was reached. A button in a cell keeps its words on one line, since the table can now be as wide as it needs.

*The name is `aria-label`, not `aria-labelledby` the caption.* `aria-labelledby` needs an `id` on the caption, and `ui.table` is a pure function with no way to know what other ids a page holds: two tables with one caption would share an id, and the second region would be named by the first's caption. The label is the caption's own text, written once by `ui.table`, so the two cannot differ.

*The region is always in the keyboard's order*, also when the table fits. Deciding by measuring needs a script, and a table that fits at a desk does not fit on a phone. One more Tab stop per table is the cost.

### 2. One function writes the head of every page Corvid writes

The pages without a viewport were each written by a `format!` of their own: three in `approval_pages`, three in `browser_answers`, one in `sign_in::dev`. They are now all written by `corvid_runtime::page_look::built_in_page(title, main)`, which writes the doctype, the language, the character set, the viewport, the title, `main`, and the look. A new built-in page cannot leave the viewport out, because it does not write a head. A part of a page sent as a page (`page_part`) uses the same head.

`ui.page` is Corvid source and cannot call that function. It writes the same two `meta` elements, and a test holds the two copies equal ([Single source of truth](../../AGENTS.md#single-source-of-truth), point 3).

Both servers draw every one of these pages through the runtime (a built server through `ffi_bridge`), so both get it.

### 3. A button looks like a button

The look said: "Buttons are quiet: text, until the pointer or the keyboard is on them." On a page whose whole purpose is two buttons, quiet is wrong: a person must find them before the pointer is on them. The rule becomes: **a button is drawn as a button**. A button that is not the solid one has the field's fill (`--field`) and ink text, the look a one-field form's button already had. This holds for Approve and Deny and for a `button_for` button in a table, which had the same weakness. Text is ink on the field colour, well past 4.5:1 in light and dark.

On the approvals page Approve and Deny are drawn alike. The solid button is "the one the form is for"; a reviewer's page is for deciding, and the page does not lean toward either answer, least of all for something that cannot be undone.

The one place that stays quiet is a card in `ui.card_columns`, where the controls open under a title when the card is reached; that is that component's own rule and it says so in the stylesheet.

### 4. A row's button is named for its row

When a page is finished (`page_look::with_the_look_it_declares`, which both servers call for every page an application answers), a `button_for` button that sits in a table row is given the row in its name:

```html
<tr><td id="corvid-row-1">Lamp</td> … <td><form data-corvid-action="give_away" …>
  <button type="submit" id="corvid-row-1-button-1" aria-labelledby="corvid-row-1-button-1 corvid-row-1">Ask to give away</button>
</form></td></tr>
```

Its accessible name is "Ask to give away Lamp". What is drawn does not change, and the name starts with the words drawn, so a person who says the button's words to voice control still reaches it (WCAG 2.5.3).

- *The row is named by its header cell* (`<th scope="row">`, which `ui.table_with_row_headers` writes) when it has one, and by its first cell otherwise.
- *`aria-labelledby`, not `aria-describedby`.* A description is said after the name and is not in a screen reader's list of buttons, which is where five buttons with one name cannot be told apart.
- *Done on the server, not by the page script*, so it holds when the script does not run, and for a reader that fetches the page.
- *Only buttons Corvid drew* (a button in a `form` with `data-corvid-action`). A table a developer wrote by hand with their own buttons is theirs. A button that already has `aria-label` or `aria-labelledby` keeps it; a cell or a button with an `id` keeps its id.
- The ids are numbered through the page. A part of a page a script fetched is left alone, because its numbers would repeat the page's; this is the narrowing, and it is on the list.

### 5. A live region, and what is said after a send

**The region.** Every page that takes Corvid's look and has a `main` is given, first in `main`,

```html
<p aria-live="polite" aria-atomic="true" data-corvid-notice tabindex="-1"></p>
```

by the step that adds the look. It is on the page, empty, from the first byte: a screen reader says words that arrive in a region it already knows, and often does not say a region that arrives with its words. It takes no room while empty. It is a live region by `aria-live`, not by `role="status"`: applications write status messages of their own with that role (`ui.form_region`, a keyed list), and a page or a test that asks for "the status" must still find the one it wrote. Six of this repository's own browser checks ask exactly that. A page with its own styling is not given an element it did not write; the page script makes the region there when it first has something to say.

**After a send that succeeded.** A plain form posted to an action is answered `303` back to its page. The next page must say the send worked, once, and the server must be the one that says it worked. Nothing a person typed may go in an address.

- The server's `303` goes to the page with the fragment `#corvid-done`. A fragment is never sent to a server, so it is in no log; it says only that a send succeeded.
- When a form to an action is submitted, the page script keeps, in the tab's `sessionStorage`: the page's path, the action, which of the page's forms for that action it was, which control had focus, and the words on its button.
- On the next page, when the fragment is there and what was kept is for this path and is under a minute old, the script removes the fragment from the address (`history.replaceState`), and writes the button's words and "done" into the region: **"Add to inventory: done."** What was kept is removed whether or not it was used, so a refused send never says "done" later.

Both halves are needed: the fragment alone could be put in a link by anyone, and what the tab kept does not know the server's answer.

*Alternatives.* A cookie set on the `303` is the usual way. It needs a new header from both servers (a built server's generated code would carry a second answer shape), it is sent with every later request until it is cleared, and a page with no script would leave it to be said on some later page. Words in the query (`?done=add_item`) reach the server's log and stay in the address on reload. Sending the form with `fetch` and never leaving the page is the form region's design (`ui.form_region`), and stays a choice the developer makes; the plain form must work with no script.

**Focus.** The rule, which this records:

1. After a send that succeeded, focus returns to the control it was sent from: the same control of the same form (the form for that action, counted among the page's forms for that action). A person adding five things stays in the form; a person pressing a row's button stays on that row's button, and when the row is gone, is on the button of the row that took its place.
2. When that form is no longer on the page, focus goes to the notice, which is at the top of `main`, so the next Tab starts from the top of the content.
3. The notice is said by the region either way. Focus is never left on `body`.

With no script the page loads as before: nothing said, the new row in the table.

### 6. A refusal clears as it is corrected

On a refused form each refused field has `aria-invalid`, a sentence under it, and a line in the list at the top. When the person changes what a refused field holds (`input` or `change`), the page script removes that field's mark, its sentence and its line, and the heading and the page's title count what is left: "Add item: two things to fix", then "one thing to fix", then "Add item" with no list. The server's refusal was about the old text; the new text has not been judged, and the browser's own check (which already says the server's sentence) takes over.

The heading's words are the server's. The page carries each heading it may need (`data-corvid-headings` on the list, one for each count from none to all), written by the function that writes the first one, so the script chooses and never words a sentence.

### 7. The refused form's page stays the form

[A refused form comes back](a-refused-form-comes-back.md) decided this: "It is the action's form, not the page it came from: Corvid cannot re-run a person's page with their half-filled form in it." Drawing the whole page again means running the page's route a second time inside the answer to a post, as the same person, on two servers that run a route in different ways, and then finding the form in what it returned. That is a slice of its own. The stronger form is filed: the page script sends the form and, on a refusal, puts the server's refused form in the place of the one on the page, so the list stays; the page of its own remains what a browser with no script is shown.

What this slice does give that page: the viewport, the live region, and marks that clear.

### 8. The redrawn `<select>`

Not a defect. A choice redrawn holding a value that was chosen has no empty option, so it cannot be left empty and `required` would do nothing; HTML also asks that a `required` select have an empty first option. A choice redrawn holding nothing is drawn as a blank form's is, with the empty option and `required`. A comment at the place says so.

### 9. A corrected form goes back to its page (found while building this)

The browser check corrected the refused form, sent it, and landed on **405 Method Not Allowed**. The thing was added; the person was told the request failed.

A refused form is drawn at the address it was posted to, `/actions/add_item`. Sent again from there, the browser's `Referer` is that address, and the way back was always the page `Referer` names. So the `303` went to `/actions/add_item`, which only takes `POST`. Every action's form, corrected after a refusal, ended this way; so did "Back" on any page reached from one.

The form drawn again now says the page it first came from, in a hidden field, `corvid_back`. The one function both servers ask for the way back (`browser_answers::back_of`) reads it:

- only from a form posted from the very address it is posted to, which is the shape of a form drawn again; a form on any other page cannot choose where its sender goes;
- only as a path of this server a person may be returned to, by the rule that already guards the page a person returns to after signing in (`sign_in::answers::return_path`): one leading `/`, no host, no backslash, no control character, not a sign-in route;
- a form from an action's address that names no such page goes to `/`, never to the action's address.

`corvid_back` joins `corvid_csrf` and `corvid_form` in the one list of a form's own fields (`FORM_OWN_FIELDS`), so both servers leave it out of the input, and an input named `corvid_back` is the existing error `E0716`.

*Alternatives.* Keeping the page in a cookie or on the server makes two tabs overwrite each other. Putting it in the address the form posts to puts it in the server's log and in `Referer`. Asking the browser to send no `Referer` from the refused form's page loses the page and sends everyone to `/`.

*Stability.* [What may change](../stability.md) says "a program that compiles without warnings on one release compiles on the next". A program with an action input or a form field named `corvid_back` no longer compiles: the error (`E0716`) names the field and says to rename it. This is the one place the change touches that promise. It is taken the way `corvid_form` was when a form gained its number: the name carries Corvid's own prefix, a warning period would mean a form whose own field and the program's field arrive under one name for two releases, and the release note says it under "what to change".

## Slices

One pull request, a commit for each finding with its test:

1. One head for every built-in page (the viewport).
2. A table scrolls in its own region.
3. A button is drawn as a button.
4. A row's button is named for its row.
5. A live region on every page, and a sent form says so.
6. A refusal clears as it is corrected.
7. A corrected form goes back to its page.
8. The browser check, at a phone's width and a desk's, in CI.

## What holds it

`scripts/verify_generated_pages_on_a_phone_and_with_a_screen_reader.py` drives one application in Chromium at 375 px and 1280 px and checks each point above; CI runs it beside the other browser checks. Unit tests in `corvid-runtime` hold the head, the row names and the region's markup; the tests that compare both servers' pages hold that a built server sends the same.

No screen reader runs in any of this. The browser's accessibility tree (names, descriptions, roles), and the order in which a live region and its words reach the page, stand in for one.

## Stability

No syntax changes. The HTML a page is sent changes: a `div` around a table, ids and `aria-labelledby` in a table's rows, one empty `p` in `main`, and a fragment on the address a sent form returns to. A test that compares a page's HTML byte for byte will see them; [what may change](../stability.md) does not promise generated markup. The fragment is removed by the page script; with no script it stays in the address, and means nothing to the server.

## Out of scope, and filed

- The refused form drawn in the page it was on (point 7).
- A row's button named for its row in a part of a page a script fetched, and a button in a list's row (`ui.list_item`), which has no first cell to be named by.
- Built-in pages say `lang="en"` whatever the server's `page language:` is, and the page script's words ("done") are English.
