# A refused entry names its field as the form does

Every entry of a refusal's `refused` list has a new key, `label`: what a page calls the field. It is the field's `shown as`, or else the label a form draws from its name.

A record whose `seats` is `Int shown as "How many seats" where between(1, 6)` and whose `due_date` is a `String`, sent as a form with `seats=9` and no `due_date`:

```json
{ "path": "seats", "in": "body", "label": "How many seats", "message": "`9` is not a number between 1 and 6", "found": "9", "rule": "between(1, 6)", "missing": false, "value": "9" }
{ "path": "due_date", "in": "body", "label": "Due date", "message": "is required", "found": "nothing", "rule": "String", "missing": true }
```

A page of your own can now name a refused field exactly as Corvid's own form names it, without a table of field names: show `label` beside `message`. An assistant reads the same words it has as the field's description in its tool schema.

- **Always present.** For a field with no `shown as` it is the label a form would draw: `due_date` is `Due date`.
- **Inside a list or a record** it is the label of the field at the end of the path: `lines[0].quantity` is the label of `quantity`. An item of a list, `days[1]`, has the list's label, and so does a record sent as the wrong kind of thing.
- **A key the type does not declare** is named from the key, as a form would name a field of that name.
- **One of an action's several parameters** is named from the parameter's name.
- **Empty** when the whole body or query is refused, which names no field.

It is the same for a JSON body, a form and a query, whichever rule refused the value, on `corvid serve` and on a built server. The published OpenAPI schema of a refusal lists `label` as text.

Nothing was removed or renamed. A program that compares a whole entry for equality, key for key, will see the new key.
