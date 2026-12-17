# A refused form comes back, holding what was typed

2026-12-17

When a person posts a form made by `form_for` to an action and a value is refused, `corvid serve` answers with the form again: every field holds what they typed, each refused field has the sentence that says what to fix under it, and focus starts on the first one. A list at the top links to each refused field.

```corvid
type Column:
    | Todo
    | Done

type Moved:
    card: Int
    position: Int

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

action move_card(move: MoveCard) -> Moved requires anyone:
    return Moved(move.card, move.position)
```

Posting `card=four&to=Done&position=900` from a browser is answered `400` with a page headed "Move card: two things to fix", the form holding `four`, `Done` and `900`, and a sentence under Card and under Position.

- A program sending JSON, or the page's own script, is answered the refusal's JSON, as before.
- Each refused field is marked for a screen reader and tied to its sentence; nothing the developer writes is needed for that.
- A server built with `corvid build --target=server` does not draw forms yet. It answers the same post with a page that says what to fix, without the form.
