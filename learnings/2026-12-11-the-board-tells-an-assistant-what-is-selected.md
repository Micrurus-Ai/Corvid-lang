# 2026-12-11: tell an assistant what is on the screen

An assistant asked to "move this one to Done" needs to know which card you mean. Give it the screen as a typed record:

```corvid-fragment
type BoardScreen:
    cards: List<Card>
    selected: Option<Card>

action read_board(by: Caller) -> BoardScreen requires permission("board.view"):
    assistants: allow "Read what is on my board: the cards, and the card I have selected."
    return BoardScreen(Card.all().order_by(row -> row.position), selected_card(by))
```

- The record is the declaration. An assistant receives `cards` and `selected` as typed values, and nothing the record does not name.
- Build the page from the same action, so the page and the assistant cannot disagree.
- The selection is a row keyed by the signed-in person, set by a **Select** button (`button_for(select_card, card.id, "Select")`).
- Leave `assistants:` off `select_card`: an assistant reads your selection and cannot change it.

`corvid new board` has all of this. The selection is per person, not per browser tab, and state that lives only in a tab (a half-typed form) does not reach an assistant yet.
