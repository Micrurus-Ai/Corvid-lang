# Filter and group by a choice column

Status: built 2026-12-11. Found by the [breadth test](../launch/breadth-test.md), finding 2.

## What was wrong

A status, a category or a priority is the column an application most often filters and totals by. In Corvid it is a choice:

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
```

Both obvious queries were refused:

```
Expense.where(e -> e.category == Food)
    column `category` is stored as JSON, so the database cannot compare it
Expense.all().sum_by(e -> e.category, e -> e.cost)
    `sum_by` groups by a column the database compares; `category` is stored as JSON
```

The way round was to read every row and add them up in the program, once per category. That is slow on a large table, and it is the first thing a developer building their own application meets.

## What changes

A column whose type is a choice of **plain options** (no option carries a value) can now be used wherever the database compares a column:

- in `where`: `==`, `!=` and `values.contains(row.column)`;
- as the key of `count_by` and `sum_by`;
- in a `unique` rule.

Nothing new is written in source. The queries above now compile and run in the database.

## Why this is exact

The refusal existed for a good reason: a value stored as JSON text can have more than one text for the same value (a `Float`, a `Map` in a different order), so comparing the text is not comparing the value.

A plain option has no such freedom. It is stored as the value's public JSON, which has sorted keys and no spacing, so `Food` is always exactly `{"fields":[],"tag":"variant","type":"Category","variant":"Food"}`. Two values are equal exactly when their stored texts are equal. On PostgreSQL the column is `jsonb`, which compares by value.

So the rule stays one rule, read by `where`, `unique` and grouping alike, with one exception that is safe by construction. The stored form does not change: a database written by 0.2.0 is filtered correctly with no migration.

## Alternatives considered

- **Store a choice as its option's name (`Food`) in a text column.** Shorter in the database and readable by other tools. It changes the stored form, so every existing database would need a migration that rewrites the column, and the [stability promise](../stability.md) says data written from 0.2.0 on stays readable. Worth doing later as a planned migration; not needed to make the queries work.
- **Compare the option's name inside the JSON** (`json_extract(category, '$.variant')`). Independent of the stored key order, but it needs new SQL in both engines, cannot use a plain index on the column, and solves a problem the stored form does not have.
- **A new stage or operator for choices.** A second spelling for `==`. Refused by "one obvious way".

## What stays refused

- **Ordering** (`order_by`, `<`): a choice has no order. The refusal stays.
- **A type with an option that carries values** (`Card(number: String)`): the value inside may have more than one stored text. The message now says so: "is stored as JSON, and its type has an option that carries values".
- **`Option<Category>`**: narrowed for now, refused by the existing message. Widening it is on the list.

## Across the tiers

- **Backend:** the filter and the grouping run in the database and can use an index on the column.
- **Frontend:** a page can show per-category totals from one query, and a `?status=Open` query value (already read as a plain option) can go straight into `where`.
- **Assistant:** an action that lists rows by status runs one query instead of reading the table.

## Non-scope

Changing the stored form; ordering choices by declaration order; `Option` of a choice; compiled (native) tables, which are not built for any column type yet.
