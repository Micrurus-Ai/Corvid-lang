# Expense tracker

A page that lists expenses with a running total and a total per category, and a form that adds one. Amounts are exact decimals, and the table numbers its own rows.

```sh
corvid migrate plan
corvid migrate up
corvid serve
```

Open `http://127.0.0.1:8080/`.

It is one of the applications of the [breadth test](../../docs/launch/breadth-test.md), which records what building it found. The form's `amount` field is a `Decimal`: what is typed arrives exact, and text that is not a number is refused with the field named before the route runs. The totals per category are one query, `sum_by(e -> e.category, e -> e.amount)`, run by the database.
