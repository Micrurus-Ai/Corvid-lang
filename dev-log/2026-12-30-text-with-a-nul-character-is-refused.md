# Text with a NUL character is refused

Readiness 1161. Three testers sent text with the character numbered 0 in it. On PostgreSQL, which cannot store it, the request was answered `500`. On SQLite it was stored and written into the page. [The proposal](../docs/proposals/text-with-a-nul-character-is-refused.md) was approved by the owner on 2026-12-30.

## What changed

- The two readers every request goes through, the decoder of a body and the reader of request text, refuse such text. Both ask one function and say one sentence.
- The decoder does so only when it reads a request. A stored row, a trace and a recorded answer are read with that off.
- A `Json` value a request brings is searched too, its keys as well: PostgreSQL refuses the character inside `jsonb` as in text.

## Decisions

- **The contract does not say it.** The proposal said that it would. That puts a pattern on every piece of text in every contract and assistant schema, for a character nobody types. The server's answer says it.
- **Other control characters are taken,** since both databases store them. Whether `not_blank` counts them as something to read is a proposal of its own.

## Tested

On Linux, on `corvid serve` and as a built server: the character in a JSON field, a list item, a map's key, an action's JSON and form, a query value, a path value, and inside and as a key of an untyped JSON body. Each is `400` with the sentence, the two servers answer alike, and a row stored with one before is still read. On PostgreSQL 16, under `corvid serve`, the build before the change answered a JSON body, a form and a query with `500`, and the new one refuses each. The 31 reference applications and the six gallery examples pass.
