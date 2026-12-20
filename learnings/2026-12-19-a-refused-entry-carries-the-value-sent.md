# A refused entry carries the value that was sent

An entry of a refusal's `refused` list has a new key, `value`: what was sent there, as JSON. A number is a number and text is text. Nothing is JSON inside a string.

`{"item": 7, "quantity": "two"}` sent to a route whose record has `item: String` and `quantity: Int`:

```json
{ "path": "item", "in": "body", "message": "must be String", "found": "a number", "rule": "String", "missing": false, "value": 7 }
{ "path": "quantity", "in": "body", "message": "must be Int", "found": "a string", "rule": "Int", "missing": false, "value": "two" }
```

`found` is still there and still what it was: a description for a person, in three encodings (JSON text, the text as typed, or the kind of thing sent). `value` is the thing itself, for a program: a client can put it back in a field, and an assistant can see what it sent without parsing a sentence.

A form's or a query's value is the text that was typed, so a form's `quantity=12` has `"value": "12"`.

## When it is left out

`value` is the one key of an entry that can be absent. Its absence does not mean nothing was sent; `missing` says that.

- **Nothing was sent there.**
- **The value is a `Secret`, or the type at that place can hold one anywhere inside it.** A record with a `Secret` field that is refused as a whole is not sent back, nor is a list of such records. A field beside the `Secret` that is refused on its own is sent back.
- **It is longer than 200 characters of JSON.**
- **The key is one the type does not declare.** No type says what it holds.

## Three things that may surprise

- When a `calc` rule of your own refuses a record that has a `Secret` inside it, `value` is the record with `"<redacted>"` in the `Secret`'s place, as `found` already showed it. A `Secret` field a rule refuses on its own has no `value`. Text that is exactly `<redacted>` is treated the same and left out.
- A list sent in a form or a query that its rule refuses as a whole has its items as they were read into their type: `[1, 2, 3]` for a list of `Int`, not `["1", "2", "3"]`. One refused text is always the text as typed.
- JSON `null` sent for a required field is a value that was sent: the entry has `"value": null` and `"missing": false`.

It is the same on `corvid serve` and on a built server. The published OpenAPI schema of a refusal lists `value` as any JSON and not required.

Nothing was removed or renamed. A program that compares a whole entry for equality, key for key, will see the new key.
