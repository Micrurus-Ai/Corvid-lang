# A labelled field keeps its rule in its schema

A field's label (`shown as "Amount"`) is published as its JSON Schema `title`. Its `description` says the field's rule in words, exactly as it does for the same field without a label: `amount: Decimal shown as "Amount" where between(0.01, 100000)` is published with `"title": "Amount"` and a description ending `a number between 0.01 and 100000`. A rule with the author's own words (`else "..."`) is described in those words. A label on a field with no rule in words is a `title` alone.

This is what an assistant sees in `tools/list` on `POST /mcp`, and what `corvid contract` and the served OpenAPI document publish. Before, the label replaced the description, so a reader was told the field's name and not what to write in it.
