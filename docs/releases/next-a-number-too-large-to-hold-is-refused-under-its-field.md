# A number too large to hold is refused under its field

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A JSON number too large to hold (`1e400`, `-1e400`, a 400-digit integer) is now refused under the field it was sent for, with the sentence the same number gets in a query. Before, the whole body was refused as JSON that cannot be read, before any field was read: no `refused` list, no `path`, no sentence. This holds for a route's body, an action's JSON input (by its parameters or as its whole input), `corvid act --json` and `T.from_json(text)`, on `corvid serve` and a built server alike:

```corvid
type Reading:
    level: Float
    count: Int
```

| Sent | Before | Now |
| --- | --- | --- |
| `{"level": 1e400, "count": 1}` | `400`, `"error": "invalid_json"`, "number out of range at line 1 column 14" | `400`, refused at `level`: `Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.` |
| `{"level": 1.5, "count": 1e400}` | the same `invalid_json` | `400`, refused at `count`: `Write a whole number between -9223372036854775808 and 9223372036854775807.` |

The refused entry has no `value`: a JSON reader such as serde_json cannot read `1e400` back and would refuse the whole answer. Its `found` names the number as it was sent and says what it is (`the number 1e400, too large to hold`, or `the out-of-range integer 1e400`). A refusal's `value` is left out on that ground wherever it would hold such a number, as it is for a value longer than 200 characters, so every answer reads with serde_json. Where a body's every refusal is listed, a second such number is listed under its own field. A `JsonValue` refuses such a number at its path too, as it cannot hold it.

Text that is not JSON for another reason is still refused as `invalid_json`, and the message still says where the fault is.

## Who is affected

A caller that read `invalid_json` as the answer to a number too large. It is now answered with the refusal of the field, which says which value to correct.

## What to do

Nothing, unless a caller matched on `invalid_json` for this case: match on the `refused` entry instead, as for any other refused value.
