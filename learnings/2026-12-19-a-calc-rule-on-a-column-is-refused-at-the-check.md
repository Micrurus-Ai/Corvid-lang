# A rule of your own on a table's column is refused by the check

`corvid check` now refuses a calc of your own written as the rule of a table's column, at the column:

```
field `batch_cost` on `Recipe`: a table's row cannot run a rule of your own yet, so `where money_amount` cannot go on a column. Write the rule on the record a form or an action takes, `type NewRecipe:` with `batch_cost: Decimal where money_amount`, and make the row from it; a range, a length and `not_blank` work on a column
```

Before, the check passed and every row then failed when it was read back, for a value the rule accepts, on the interpreter and in a built program alike.

What to write instead: put the rule on the record the form or the action takes, and make the row from that record.

```corvid-fragment
type NewRecipe:
    batch_cost: Decimal where money_amount else "Write a cost with at most two decimal places"

table Recipe:
    key id: Int numbered
    batch_cost: Decimal
```

`between`, `len_between` and `not_blank` work on a column as before. A table's row running a rule of your own, on both engines, is still to come.
