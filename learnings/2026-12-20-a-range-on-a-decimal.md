# A range on a `Decimal`

`between` now holds a `Decimal` to a range, as it holds an `Int`:

```corvid
type NewInvoice:
    customer: String where len_between(1, 80)
    amount: Decimal where between(0.01, 100000)
```

It goes on a record's field, a parameter and a table's column. Each bound is written in digits, with or without a point, and the amount is compared with them exactly: `0.01` is accepted and `0.009` is refused, `100000.00` is accepted and `100000.01` is refused. A number in the source that is outside the range is a compile error. A value from a form, a query, a JSON body, an action's input, a model's answer or `from_json` is refused in words, "a number between 0.01 and 100000", and a refused form comes back with that sentence beside the field.

A form's field for a `Decimal` is a text field, so the browser checks the shape of what is typed and the server checks the range. A published schema carries the range as each bound's exact text (`x-corvid-minimum`, `x-corvid-maximum`) and in the field's description, never as a numeric `minimum`, because a `Decimal` travels as a string.

**Where it runs today.** On the interpreter: `corvid run`, `corvid serve` and `corvid test`. A native build does not check the rule yet: `corvid build` refuses a program whose code makes such a value, naming the rule, and never builds one that keeps it unchecked. `corvid run` runs such a program on the interpreter and says so.

A range does not limit the digits after the point: `0.015` is inside `between(0.01, 100000)`. The rule for that, `at_most_places`, is not built yet.
