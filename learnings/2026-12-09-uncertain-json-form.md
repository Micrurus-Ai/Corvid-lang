# 2026-12-09: sending a confidence to the page

```corvid
type Triage:
    ticket: String
    priority: Uncertain<String>

server desk:
    route GET "/triage" -> json Triage:
        return Triage("printer on fire", classify("printer on fire"))
```

The response is:

```json
{"ticket": "printer on fire", "priority": {"value": "urgent", "confidence": 0.62}}
```

A field declared `Uncertain<T>` always has both keys. A sure value put in it is written with `"confidence": 1.0`. `Triage.from_json(text)` reads the same form, and refuses a bare `"urgent"` there.

The generated TypeScript type is `priority: { value: string; confidence: number }`, and OpenAPI describes the same object.

Limits today:

- A program that declares `Uncertain<T>` in a record field or a route runs on the interpreter; `corvid build` refuses it by name.
- Not yet (`E0263`): a route's parameters or body, a tool's or a prompt's signature, a table column.
- The Python, Kotlin and Swift SDKs read the object and give you the value; the confidence is not surfaced there yet.
