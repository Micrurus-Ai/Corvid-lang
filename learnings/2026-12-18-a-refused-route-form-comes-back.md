# A refused route form comes back holding what was typed

2026-12-18

A form posted to a route that reads one, refused for a value, now comes back to a person's browser like an action's form:

```corvid
route POST "/books" form Book -> html:
    return ui.page("Added", [ui.text(body.title)])
```

Sending the form with an empty title answers `400` with a page headed "Book: one thing to fix". It lists each refused field, linked to the field. Below the list is the form again, holding what was typed, with the reason under the refused field and focus on it, then Back.

Before, the page said only "Bad Request" and "form param `title`: an empty value is not text of 1 to 80 characters", and what was typed was lost.

The same page comes from `corvid serve` and from a built server. A program that asks for JSON gets the same `400` JSON as before.

The form's button says "Send", because the refusal does not carry the label the page gave it.
