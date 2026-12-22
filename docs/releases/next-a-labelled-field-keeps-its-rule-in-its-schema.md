# A labelled field keeps its rule in its schema

This page is the record the next release's notes copy under "what changed". It is not a release's notes by itself.

## What changed

A field's label is now its JSON Schema's `title`, and no longer its `description`. This is what an assistant reads in `tools/list` on `POST /mcp`, and what `corvid contract` and the served OpenAPI document publish under `components/schemas`.

Before, a field written

```corvid
public type Payment:
    amount: Decimal shown as "Amount" where between(0.01, 100000)
```

was published with `"description": "Amount"`. The label took the place of the sentence that says the rule, so a reader of the schema was told what the field is called and not what to write in it. Now it is published with

```json
"title": "Amount",
"description": "an exact decimal number written as a string, such as \"19.99\"; a number between 0.01 and 100000"
```

which is the description the same field has without a label.

- A label on a field with no rule in words is a `title` alone. The field has no `description` where before it had the label.
- A rule with the author's own words (`else "Book 1 to 6 seats"`) is described in those words, as the refusal says them.
- A field without a label is published as before.

## What did not change

The keys a validator reads (`type`, `minimum`, `maximum`, `pattern`, `x-corvid-minimum`, `x-corvid-maximum`, `x-corvid-max-decimal-places`) are unchanged. So is the label in a form, in a refusal's `label`, and in the application contract's `label` key.

## If your code read the description

A client that read a field's `description` to find its label reads `title` now. `title` and `description` are annotations, words for a person; neither changes which values are accepted.
