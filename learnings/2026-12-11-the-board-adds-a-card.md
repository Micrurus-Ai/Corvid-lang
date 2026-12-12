# 2026-12-11: the board starter adds cards

`corvid new board` now makes a board you can add to. The whole feature is one action and one line on the page:

```corvid-fragment
type NewCard:
    title: String where len_between(1, 80)

action add_card(new: NewCard) -> Card requires permission("board.edit"):
    assistants: confirm "Add a card to the Planned column."
    return Card.add(new.title, Planned, 0)
```

```corvid-fragment
if by.permissions.contains("board.edit"):
    parts.append(View(form_for(add_card, "Add card")))
```

- The form's field, its 1 to 80 character rule and its refusal message come from `NewCard`.
- The table numbers the card (`key id: Int numbered`), so no number is chosen in source.
- An editor's assistant is offered the same action and waits for the editor to confirm; a viewer's is not offered it.
- A viewer is not shown the form, and a post made anyway is refused with 403.
