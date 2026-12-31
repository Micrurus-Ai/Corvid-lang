# Text with a NUL character is refused

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

**A request whose text holds a NUL character (the character with the number 0) is refused,** under the name of its field, with "Write text without a NUL character (the character with the number 0)." No keyboard types one; it arrives from a broken script, a file read with the wrong encoding, or somebody looking for a weakness. The owner approved this on 2026-12-30.

| A request that brings `ab\u0000cd` | Before | Now |
| --- | --- | --- |
| to a program on PostgreSQL that stores it | `500` | `400`, naming the field |
| to a program on SQLite that stores it | stored, and written into the page | `400`, naming the field |

It holds for a JSON body, a form, a path or query parameter, an action's input, an item of a list, a map's key, and text inside a `Json` value, on `corvid serve` and on a built server. Text already stored or recorded is still read. `Bytes` and other control characters are taken as before.
