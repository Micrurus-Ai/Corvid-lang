# 2026-12-09: an action that answers how sure it is

```corvid
action priority(ticket: String) -> Uncertain<String> requires anyone:
    return classify(ticket)
```

`POST /actions/priority` answers:

```json
{"value": "urgent", "confidence": 0.7}
```

The generated TypeScript caller returns `{ value: string; confidence: number }`, and an assistant that calls the action reads the same object. A value the action wrote itself is sent with `"confidence": 1.0`.

Before this, the server sent the bare `"urgent"` while the generated client expected the object.

Limits today:

- A program with such an action runs on the interpreter; `corvid build` refuses it by name.
- An action's input and a route's body read the same pair: see [handing a program a value and how sure you are](2026-12-09-request-inputs-confidence.md).
