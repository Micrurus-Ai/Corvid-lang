# 2026-12-14: a long text field grows with what you write

A form made by `form_for` now draws a text field that allows more than 100 characters as a box that grows:

```corvid-fragment
type Ask:
    message: String where len_between(1, 200)
```

It is one line tall when empty and shows every line after that. Enter sends; Shift+Enter starts a new line. A field with a shorter limit, or none, is a one-line box as before.

Nothing changes in what is posted or checked. If a test of yours looks for `<input ... name="message">` on a field this long, it is now a `<textarea>`.
