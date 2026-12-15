# 2026-12-14: `address_for`, an address of your own program that the compiler checks

When a page needs the address of one of your routes, do not build the string. Ask for it:

```corvid-fragment
ui.link("Owls", address_for("GET /search", Search("owls", 5)))      # /search?term=owls&limit=5
ui.redirect_page("en", "Saved", address_for("GET /search", body))   # after a saved form
address_for("GET /")                                                # a route that reads no query
```

The route must be declared in the same file, be a `GET` with a fixed path, and the values must be its query record. Rename the route or a field of the record and the line is a compile error, never a dead link. Values are encoded for you.

Not yet: a path with a part to fill in (`/notes/{id}`), a route declared in another module, and native builds. Each is refused with a message that says so.
