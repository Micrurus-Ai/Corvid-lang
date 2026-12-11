# Expense tracker

A page that lists expenses with a running total and a total per category, and a form that adds one. Amounts are exact decimals, and the table numbers its own rows.

```sh
corvid migrate plan
corvid migrate up
corvid serve
```

Open `http://127.0.0.1:8080/`.

It is one of the applications of the [breadth test](../../docs/launch/breadth-test.md), which records what building it found. Two things here are ways round a gap, and each says so in that page: the amount arrives as text and is read with `parse_decimal()`, because a form cannot have a `Decimal` field yet; and the totals per category are added up in the program, because a query cannot filter or group by a column of variants yet.
