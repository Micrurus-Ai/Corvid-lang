# 2026-12-14: a form to a signed-in route carries its token

A form made by `form_for` can now post to a route that requires a signed-in person:

```corvid-fragment
route GET "/" -> html requires authenticated:
    return ui.page("Desk", [View(form_for("POST /notes", "Save note"))])

route POST "/notes" form Note -> html requires authenticated:
    return ui.page("Saved", [ui.text("Saved: " + body.text)])
```

Before, the form compiled and every post was refused with `403 csrf validation failed`, because a plain form cannot send the `x-csrf-token` header.

What to know:

- The form carries a hidden `corvid_csrf` field. The page script fills it from the `corvid_csrf` cookie when the form is submitted, and the server checks it exactly as it checks the header.
- A `GET` form carries no token: its fields go in the address.
- A program (not a browser) still sends the `x-csrf-token` header.
- `corvid_csrf` is reserved: a route's `form` record may not have a field of that name.
- A form you write by hand in your own HTML has to send the token itself.
