# A saved form is not sent twice

**Status:** decided 2026-12-14. Slice 1 (the book and a held example) is built with this proposal. Slice 2 is built as `address_for` and slice 3, the real `303`, is built too (see the amendments at the end). Market readiness item 133, from the second AI tester.

## The problem

A form posted to a route is answered with a page:

```corvid-fragment
route POST "/save" form Search -> html:
    return match io_write_text("saved-search.txt", body.term):
        Ok(_) -> search_page(body)
        Err(message) -> ui.page("Save failed", [ui.text(message)])
```

The browser is now showing the answer to a `POST`. Reloading sends the form again, after a warning most people click through; so does coming back to the tab after the browser discarded it. A save runs twice. Every web framework meets this and answers the same way: after a `POST` that changed something, send the browser to a page it can safely reload.

Measured 2026-12-14 in headless Chromium against `corvid serve`, submitting a form and reloading once:

| The route answers with | Forms sent | Address shown | Back goes to |
|---|---|---|---|
| a page (`ui.page`) | 2 | `/save` | the form |
| `ui.redirect_page` | 1 | the destination | the form |

So Corvid can already do it: `ui.redirect_page` answers a document that moves the browser on and replaces the history entry. The book's form example does not use it, and nothing tells a reader that the first form shown is the unsafe one.

Two things are still weak after pointing the book at `ui.redirect_page`:

1. **The destination is a string the author builds.** To go back to the search with its term, the author must write the address and encode the values by hand. Nothing checks that the route exists or that the values fit its query, which is exactly what `form_for("GET /search", request, …)` already checks for a form.
2. **It is a document, not an HTTP redirect.** A program posting the same form gets `200` and HTML with a refresh in it, where it expects `303 See Other` and a `Location`.

## The design

### Slice 1, built now: the book shows the safe form

The form example's save route answers `ui.redirect_page`, the paragraph under it says why in two sentences, and the example is held by a test that posts the form and reads where the answer sends the browser.

### Slice 2: `redirect_to`, a destination the compiler checks

```corvid-fragment
route POST "/save" form Search -> html:
    return match io_write_text("saved-search.txt", body.term):
        Ok(_) -> redirect_to("GET /search", body)
        Err(message) -> ui.page("Save failed", [ui.text(message)])
```

`redirect_to(target, values)` is `form_for`'s sibling. The target is a route literal checked the same way: the route must be declared, must be a `GET`, and `values` must be its query record. The address is built from the record by the rule the server reads a query with, so what is written is what is read. `redirect_to("GET /done")` goes to a route that takes no query.

It replaces the hand-built string in every example. `ui.redirect_page` stays for what it was made for, a page that moved, where the destination is an address and not a route of this program.

### Slice 3: a real `303`

A route that returns `redirect_to(...)` answers `303 See Other` with `Location`, to a browser and to a program alike, and the contract and the OpenAPI document say so. Until this slice, slice 2 answers the document `ui.redirect_page` answers, and the reference says that plainly.

## Alternatives considered

- **Redirect every successful form post automatically**, back to the page it came from, as a form to an action does. A route's page is its answer: many routes answer a form with the result itself (a preview, a search). Only the author knows which posts changed something. Refused.
- **A new result kind, `-> redirect`**, with the route returning an address. It splits one route's two answers (moved on, or "save failed" as a page) across result kinds, and the address is still an unchecked string.
- **Teach `ui.redirect_page` to take values.** It lives in the standard library and cannot see the program's routes; the check is the point.
- **Only fix the book.** That is slice 1. It leaves the hand-encoded destination, which is where the next person gets it wrong.

## Using all three tiers

- **Backend knows:** every route and its query record. So a destination is checked like a call, and a renamed route or query field points at every `redirect_to` that used it.
- **Frontend gets for free:** a reload that is safe, an address bar that shows a page and not a `POST`, and a Back button that returns to the form.
- **AI:** an assistant does not post forms; it calls actions. For a coding assistant, the compiler's "what calls this route" answer includes `redirect_to`, as it includes `form_for`.

## Amendment, 2026-12-14: slice 2 is `address_for`

Slice 2 was written as `redirect_to(target, values)`, which answers the redirect itself. Built, it is one step smaller and more useful:

```corvid-fragment
route POST "/save" form Search -> html:
    return match io_write_text("saved-search.txt", body.term):
        Ok(_) -> ui.redirect_page("en", "Saved", address_for("GET /search", body))
        Err(message) -> ui.page("Save failed", [ui.text(message)])
```

`address_for(target, values)` is the checked address and nothing else: a `String`. The check is exactly the one this proposal asked for (the route is declared, is a `GET` with a fixed path, and the values are its query record), and the address is written field by field with the text a form sends, so what is written is what the server reads.

Why this and not `redirect_to`:

- **It composes.** The same address goes in a redirect, a link (`ui.link("Owls", address_for(...))`) or anywhere a page names a place in its own program. `redirect_to` would have checked the destination of a redirect only, and the next hand-built address would have been a link.
- **One copy of the redirect document.** `redirect_to` answering a document would have needed that document a second time, in the runtime, beside `ui.redirect_page` in the standard library.
- **Nothing is lost for slice 3.** A real `303` still needs the route to say "moved on" in a way the server can read; that is slice 3's design, and it will take an address made this way.

*Widened 2026-12-15:* a path with parts to fill in takes them after the route, in the order the path names them: `address_for("GET /notes/{id}", note.id)`. Each is checked against the type the path declares, and an empty part is refused when the address is made, since it would be the address of another page.

Narrowed for now: the route is one this module declares, as `form_for`'s is; and a native build refuses `address_for` by name. The readiness list carries the widening with item 133.

## Amendment, 2026-12-15: the real `303`

A page made by `ui.redirect_page` is answered `303 See Other` with its destination in `Location`, to a browser and a program alike. The page is still the body.

- **No new word in source.** The route already says "moved on" by returning `ui.redirect_page(...)`. The page carries a mark, and the server reads it. `redirect_to` is not needed: `ui.redirect_page(language, title, address_for(...))` is the checked form.
- **Only an address of this application goes in `Location`.** A destination on another site, in any spelling (`https://…`, `//…`), stays a document and is answered `200`. A redirect header to an address the program computed is how a server becomes a way of sending people anywhere; an outside destination needs an allowlist, which is not built.
- **`303` for every method.** After a `POST` it is the status that says "now `GET` this". For a page that moved it is still true, and one status is one thing to learn.

Narrowed for now, filed with item 133: the OpenAPI document does not yet list `303` among a route's answers, because which routes can move on is not known without reading their bodies.

## Non-scope

- A redirect to another site. A destination is a route of this program; an outside address would need an allowlist, as outbound HTTP has.
- Flash messages ("Saved") carried across the redirect.
- Native builds: `form_for` is interpreter-only today, and `redirect_to` follows it, refused by name until forms are native.
