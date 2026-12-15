# 2026-12-15: a model names a variant before it writes its fields

A prompt that returns a sum type now works much better with OpenAI's models.

```text
choice Step:
    Plan(goal: String)
    Add(card: NewCard)
    Move(moves: List<CardMove>)
    Say(text: String)

prompt next_step(message: String, board: BoardScreen) -> Step:
    ...
```

OpenAI has a model write an answer's properties in the order the schema lists them. Corvid used to list a variant's fields before its name, so the model wrote the contents first and was then held to whichever variant those contents belonged to. On the starter board that meant "Added 1 card" in answer to a request to plan or to move.

Corvid now sends the name first. Nothing in your program changes, and answers, traces and replay have the same shape as before.

Still to come: a record's fields are sent in alphabetical order, not the order you declared them, so declaring `reasoning` before `answer` does not yet make a model write its reasoning first.
