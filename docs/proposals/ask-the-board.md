# Ask the board's assistant

Status: built 2026-12-11. [Launch plan](../launch/launch-plan.md), spotlight 4 and the demo's second beat (market readiness item 102): the model calls the application, through the same action as the button.

## What it shows

A person selects a card and types "Move this one to Done". The application gives a model the selected card as typed data, the model answers with a typed step, and the move is carried out by `move_card`, the action the page's own buttons post to. No screenshot is taken and no page is parsed, and there is one definition of what moving a card means.

The planning step already shows the application calling the model for data. This is the other direction: the model's answer chooses what the application does.

## The program

```corvid-fragment
choice Step:
    Move(to: Column)
    Say(text: String)

type Ask:
    request: String where len_between(1, 200)

prompt next_step(request: String, card: Card) -> Step:
    """
    A person is looking at a task board and has selected this card: {card}
    They ask: {request}
    Answer with one step. Move the card to a column (Planned, InProgress or Done), or Say a short reply.
    """

agent moved(card: Card, to: Column) -> String:
    return match move_card(MoveCard(card.id, to, card.position, card.revision)):
        Ok(now) -> "Moved \"" + now.title + "\" to " + column_label(now.column) + "."
        Err(conflict) -> "That card changed before it could be moved. Ask again."

action ask(new: Ask, by: Caller) -> String requires permission("board.edit"):
    return keep_reply(answered(new.request, by), by)
```

`answered` reads the person's selected card, asks `next_step`, and carries out the step; `keep_reply` stores what the assistant said so the page can show it.

## Decisions

**The model answers with a typed step, not text.** `Step` is a `choice`: move the card to a column, or say something. The compiler requires both to be handled, and a column the model invents is refused when its answer is read. There is nothing to parse.

**A move goes through `move_card`.** The assistant has no second way to change a card. The move carries the revision of the card the model was shown, so if someone moved it meanwhile the action's own conflict check refuses it, and the reply says so.

**The model is shown the selected card, not the whole board.** "This one" is the point: the typed screen state from [the board's screen](the-board-tells-an-assistant-what-is-selected.md). It also keeps the question the same whatever else is on the board, which the recorded answer below needs. Asking about other cards is the planned next step, and needs no new mechanism.

**The first run needs no key.** The starter ships one recorded answer: for "Move this one to Done" with the seeded card "Review the changes" selected. The form opens holding that request. Any other request, or the same one after the card has changed, says that the assistant could not answer and how to switch to a live model.

**The person's own request runs at once.** An assistant acting from outside the application proposes a move and waits for the person to confirm. Here the person typed the request into their own page, signed in; the action runs as them and needs `board.edit`. How the move appears in the page's activity list, and whether it can be undone from there, has not been checked.

**The reply is kept, per person, and shown on the page.** A form posted to an action returns to the page, so a reply has to live somewhere the page reads. A row keyed by the person is the same shape as the selection.

## Alternatives considered

- **Give the model tools and let it call `move_card` itself in a loop.** More general, and the right design for a long conversation. For one request about one card, a typed answer is one model call, costs less, and is easier to follow in a demo. The general loop is not ruled out by this.
- **A route that returns the page with the reply,** instead of an action and a stored reply. A protected route's plain form has no token field today, and the reply would vanish on the next load.
- **Streaming the reply.** Not needed for one short step.

## Across the tiers

- **Backend:** one action, `move_card`, is the only way a card moves, whoever asks.
- **Frontend:** the box is `form_for(ask, Ask("Move this one to Done"), "Ask the assistant")`; the reply is a line on the page.
- **Assistant:** the model receives typed state and returns a typed step; an outside assistant still uses `read_board` and `move_card` with confirmation.

## Non-scope

A conversation with memory; requests about cards that are not selected; adding or planning cards by asking; streaming.
