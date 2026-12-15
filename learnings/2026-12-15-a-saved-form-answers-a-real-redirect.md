# 2026-12-15: `ui.redirect_page` is now a real HTTP redirect

A route that returns `ui.redirect_page(language, title, address)` is answered `303 See Other` with `Location: address`. Browsers go there as before; a program that posts your form is now redirected too, where it used to get `200` and a page.

```corvid-fragment
route POST "/save" form Search -> html:
    return match io_write_text("saved-search.txt", body.term):
        Ok(_) -> ui.redirect_page("en", "Saved", address_for("GET /search", body))
        Err(message) -> ui.page("Save failed", [ui.text(message)])
```

Nothing in your source changes. The address must be one of your own application's (it starts with `/`); an address on another site is still sent as a page with a link and is not put in a redirect header.

If a client of yours expected `200` from such a route, it now gets `303`.
