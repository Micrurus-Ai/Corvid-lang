# 2026-12-14: answer a form that saves with a redirect page

A route that answers a `POST` with the page itself leaves the browser showing the answer to that `POST`. Reloading sends the form again, and the save runs twice. Answer a form that changes something with a page that moves the browser on:

```corvid-fragment
route POST "/save" form Search -> html:
    return match io_write_text("saved-search.txt", body.term):
        Ok(_) -> ui.redirect_page("en", "Saved", "/")
        Err(message) -> ui.page("Save failed", [ui.text(message)])
```

Measured in a browser: the form is sent once, the address bar shows the destination, and Back returns to the form.

A form that only shows a result, such as a search or a preview, can answer with the page.

Coming: `redirect_to("GET /search", body)`, where the compiler checks the destination the way it checks `form_for`'s target. See `docs/proposals/a-saved-form-is-not-sent-twice.md`.
