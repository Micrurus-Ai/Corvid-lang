# 2026-12-11: filter and group by a choice column

A column whose type is a choice of plain options can be filtered, grouped and made unique, in the database:

```corvid-fragment
choice Category:
    Food
    Travel
    Office

table Expense in money:
    key id: Int numbered
    what: String
    cost: Int
    category: Category

agent summary() -> String:
    food = Expense.where(e -> e.category == Food).count()
    travel_or_office = Expense.where(e -> [Travel, Office].contains(e.category)).count()
    totals = Expense.all().sum_by(e -> e.category, e -> e.cost)
    return food.to_string() + " food, " + travel_or_office.to_string() + " other"
```

- `==`, `!=` and `values.contains(row.column)` work in `where`.
- `count_by` and `sum_by` give one entry per option that has rows; `totals[Office]` is `None` when there are none.
- `unique category` allows one row per option.
- Nothing changes in the database: existing rows are filtered correctly with no migration.

Still refused, each with its reason: `order_by` on a choice (it has no order), a type with an option that carries a value (`Card(number: String)`), and `Option<Category>` (planned).

The reference is [Tables](../docs/reference/tables.md); the reasoning is in [the proposal](../docs/proposals/filter-and-group-by-a-choice-column.md).
