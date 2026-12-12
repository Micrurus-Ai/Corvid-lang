# 2026-12-11: let a model's answer choose what your program does

Return a `choice` from a prompt, and `match` on it:

```corvid-fragment
choice Step:
    Move(to: Column)
    Say(text: String)

prompt next_step(request: String, card: Card) -> Step:
    """
    A person is looking at a task board and has selected this card: {card}
    They ask: {request}
    Answer with one step. Move the card to a column (Planned, InProgress or Done), or Say a short reply.
    """
```

- The model cannot answer outside the options; a column it invents is refused when the answer is read.
- `match` makes you handle every option.
- Carry the step out through the action your page already uses (`move_card`), so there is one way a card moves.
- The card is passed as typed data. Nothing is read off the page.

`corvid new board` has this as its **Ask the assistant** box. With no key it answers one request, "Move this one to Done" for the seeded card, from `answers/next_step.jsonl`. A complete small example is in the [prompts chapter](../docs/book/11-prompts.md#an-answer-that-chooses-what-happens).
