# A table's field can have a JSON name of its own

`@json(key: "text")` on a table's field names it in JSON: in what an action takes and answers, and in the page. The column keeps the field's name, and so do queries: `Expense.where(e -> e.note == "Taxi")`. It works the same under `corvid serve` and on a built server. Before 0.2.7 a built server could not add a row to such a table. A table's key cannot have a JSON name.
