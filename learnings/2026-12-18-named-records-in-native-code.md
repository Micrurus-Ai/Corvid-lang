# A record written with named fields runs in a built program

2026-12-18

`corvid build` now builds a program that writes a record with named fields. That includes one copied from another record with changes, and one built inside a `match` arm. Before, any such record kept the whole program on the interpreter.

```corvid
action move_card(move: MoveCard) -> Result<Card, Conflict<Card>> requires permission("board.edit"):
    return match Card.get(move.card):
        Some(card) -> Card.save(Card { column: move.to, position: move.position, revision: move.revision, ..card })
        None -> Err(Deleted)
```

- The record is built in the same order as on the interpreter: `..card` first, then each named field as written.
- If two fields break their rules, the same field is reported on both. With `..card`, that is the one declared first. Without it, it is the one written first.
- A `match` arm can now hold `Ok(...)`, `Err(...)`, `Some(...)`, a record with named fields, and a table call, in a built program as on the interpreter.
