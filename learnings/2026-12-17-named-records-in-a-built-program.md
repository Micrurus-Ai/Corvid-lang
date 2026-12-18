# A built program builds a record with named fields

2026-12-17

`corvid build` now builds a record written with named fields, with or without the rest of another record, and runs it as `corvid run` does.

```corvid
action move_card(move: MoveCard) -> Result<Card, Conflict<Card>> requires permission("board.edit"):
    return match Card.get(move.card):
        Some(card) -> Card.save(Card { column: move.to, position: move.position, ..card })
        None -> Err(Deleted)
```

- Before, `corvid build` refused every named record and pointed at positional construction (`Card(...)`) instead.
- The order is the same on both: the spread first, then the named fields as written, then each field's rule. A field outside its rule stops the run with the same sentence on both.
- A `match` arm may now hold a table call, a named record, `Ok(...)`, `Err(...)`, `Some(...)` and `None`.
- The starter board (`corvid new board`) gets past `move_card` and its `atomic:` block. It is next refused at `button_for`, which forms in a built program bring.
