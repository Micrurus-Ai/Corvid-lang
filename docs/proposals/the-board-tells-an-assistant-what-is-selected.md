# The board tells an assistant what is on the screen

Status: built 2026-12-11. [Launch plan](../launch/launch-plan.md), spotlight 5; market readiness items 107 and 53.

## The claim this is for

"An assistant is given the screen as typed state, not screenshots." Today the board's assistant can read every card (`list_cards`) and move one, but it is not told the one thing a person means by "this one": the card they have selected. A person who says "move this to Done" has to name the card.

## What exists, and is kept

The [earlier decision](declared-screen-state.md) stands: **a typed read action is the declaration of what an assistant may read of a screen.** Its result record selects the fields, its `requires` checks who may read, and its `assistants: allow` line offers it. Nothing reaches an assistant that the record does not name, and nothing is offered unless the source says so. The review desk example already works this way.

That design needs no new syntax, and this slice adds none.

## What this slice adds

The board gets what a screen has and a list of rows does not: **a selection.**

```corvid-fragment
table Selection:
    key person: String
    card: Int

type BoardScreen:
    cards: List<Card>
    selected: Option<Card>

action select_card(card: Int, by: Caller) -> Option<Card> requires permission("board.view"):
    return match Card.get(card):
        Some(found) -> remember(found, by)
        None -> None

action read_board(by: Caller) -> BoardScreen requires permission("board.view"):
    assistants: allow "Read what is on my board: the cards, and the card I have selected."
    return BoardScreen(Card.all().order_by(row -> row.position), selected_card(by))
```

- Each card has a **Select** button; the selected card says so on the page.
- The page is built from `read_board`, the same action the assistant calls, so the two cannot show different boards.
- An assistant's `read_board` call returns the `BoardScreen` as typed JSON: the cards, and `selected` as a whole card or nothing.
- `select_card` has no `assistants:` line. What a person has selected is theirs to change.

## Decisions

**The selection is kept by the server, per person.** The alternative is to keep it in the page and send it with each assistant call. A remote assistant (one that reaches the application over `/mcp`, not one running inside the tab) cannot see the page, so the page would have to report its state to the server anyway. Keeping the selection as a row means the existing machinery carries it: the verified caller picks the row, the read is checked by `requires`, and a second tab or a phone sees the same selection.

The cost is stated plainly: **this is the person's selection, not one browser tab's.** Two tabs share it. Unsaved state that exists only in a tab, such as a half-typed form, still does not reach an assistant; that needs the page to report to a verified screen instance, and stays on the list (item 53).

**The screen record names whole cards.** A card has no private column today. When one is added, it reaches an assistant only if `BoardScreen` is changed to carry it, because the record is the declaration; the test holds this with a private table the screen record does not name.

**`list_cards` stays offered.** It is the plain list; `read_board` is the screen. Removing it would break assistants and scripts already using it for no gain.

## Alternatives considered

- **A `screen` declaration on the route**, naming the record an assistant may read. It would say in a second place what the read action's result type already says, and the compiler could not check that a page shows no more than the record, since a page may rightly show the person things an assistant may not read. Item 53 keeps the question of a compiler-held link open.
- **MCP resources** as a second, read-only channel. A read action offered with `allow` already is one, with the permission check and the activity record that actions have.
- **Read the page.** That is the screenshot approach with extra steps: untyped, stale, and it discloses whatever is rendered.

## Done when

- An assistant's `read_board` returns typed cards and the selected card, and after the person selects another card the next read names the new one.
- A person's selection is not another person's.
- Data the screen record does not name does not appear in what the assistant receives.
- A viewer's assistant can read the board; a person who is not signed in cannot.
- The README's sentence has a test named in the front-page claims file.

## Across the tiers

- **Backend:** one read action is the page's data and the assistant's view.
- **Frontend:** the Select button is `button_for(select_card, ...)`; the page marks the selected card from the same record.
- **Assistant:** receives typed state and can act on "this card" through `move_card`, which still waits for the person to confirm.
