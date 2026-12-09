# 2026-12-09: handing a program a value and how sure you are

```corvid
action file_ticket(priority: Uncertain<String>) -> String requires signed_in:
    if priority.confidence() < 0.8:
        return "sent to a person"
    return "filed as " + priority.ignoring_confidence()
```

The caller sends:

```json
{"priority": {"value": "urgent", "confidence": 0.4}}
```

A route's body works the same way: `route POST "/guess" body Uncertain<String> -> json Float`.

- A bare `"urgent"` where the pair is expected is a 400 that names the shape.
- A route's path and query cannot be `Uncertain<T>` (`E0263`): a URL has no place for a confidence. Take it in the body.
- A form field or a `corvid act` flag cannot carry one; send JSON.
- The confidence is as trustworthy as whoever sent it. `requires` decides who that can be.
- A program with such an action or route runs on the interpreter; `corvid build` refuses it by name.
