# 2026-12-10: a value a range refuses is described in words

When a value breaks a `between` or `len_between` refinement, whoever sent it is now told in words:

```text
form param `customer`: an empty value is not text of 1 to 80 characters
query param `priority`: `9` is not a number between 1 and 5
query param `tags`: a list of 3 items is not a list of at most 2 items
at `lines[0].quantity`: expected a number between 1 and 99, found 100
```

Before, these quoted the source: "is not a value len_between(1, 80)".

What to know:

- It is the same for a form, a query, a path, a JSON body, an action's input and `T.from_json`, on `corvid serve` and in a built server.
- A model's reply and a tool's result that break a range still quote the source (market readiness item 62b).
- The `expected` field of a `400 invalid_body` answer carries the words too. A client that compared it with the old text must change.
- The error the program's author sees is unchanged and still quotes the source: "`Search.limit` must be between(1, 50), but this value is 500".
- A range cannot carry a message of your own yet. A calc rule can: `where valid_sku else "Use SKU-123456"` (market readiness item 62a).
