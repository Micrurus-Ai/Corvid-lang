# 2026-12-09: a form with nothing filled in

Leave the values out of `form_for` and the form opens blank:

```corvid
add = View(form_for(add_card, "Add card"))
search = View(form_for("GET /search", "Search"))
```

Text starts empty. A number, a `Bool` and a choice of variants must be filled in before the browser sends the form, and a choice opens on no variant, so nothing is picked for the person. The server checks what arrives against the record's types and `where` refinements, as for any input.

Use it for a form that creates something. To edit what exists, pass the values as before: `form_for(move_card, MoveCard(card.id, Done, 0), "Move")`.

For now, the record a blank form is drawn from must be declared in the same module.
