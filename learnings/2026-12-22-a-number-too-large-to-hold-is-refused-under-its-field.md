# A number too large to hold is refused under its field

A JSON number too large to hold is refused at the field it was sent for, with the sentence the same number gets in a query:

```corvid
type Reading:
    level: Float
    count: Int
```

Sending `{"level": 1e400, "count": 1}` is answered `400`, with the refused entry:

```json
{"path":"level", "found":"the number 1e400, too large to hold", "message":"Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.", ...}
```

The entry has no `value`: a JSON reader such as serde_json cannot read `1e400` back and would refuse the whole answer, so `found` names the number as it was sent instead. A refusal's `value` is left out for that reason wherever it would hold such a number, so every answer reads with serde_json.

and `{"level": 1.5, "count": 1e400}` is refused at `count` with `Write a whole number between -9223372036854775808 and 9223372036854775807.`

It used to be refused as JSON that cannot be read (`invalid_json`, "number out of range"), before any field was read, so the answer did not say which value to correct.

The same holds for `-1e400`, `1e999999` and a whole number of hundreds of digits; for a route's body, an action's JSON input, `corvid act --json` and `Reading.from_json(text)`; and on `corvid serve` and a built server alike. A `JsonValue` refuses such a number at its path too.

Text that is not JSON for any other reason, such as `{"level": 1e400,`, is still refused as `invalid_json`, and says where.
