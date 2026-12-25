# The amount check follows totals, choices and options

The compiler's check that an amount fits the currency `format_currency` shows it in now follows the digits after the point through more of a program, so a correct program is no longer warned about.

```corvid
table Expense in money:
    key id: Int numbered
    category: String
    amount: Decimal where at_most_places(2)

agent page() -> String:
    total = Expense.all().sum(e -> e.amount)
    return total.format_currency("USD", "en-US")
```

This gave the warning `W0501` before, though every amount in the column has at most two places. It now gives nothing.

What is followed now, beside what was before:

| The amount | Digits after the point |
| --- | --- |
| A table's `sum(e -> e.amount)`, or each total of `sum_by` | at most what the column allows; no rows give `0`, which has none |
| A table's `min` or `max` of a column | what the column allows |
| `a if urgent else b`, or a `match` that gives an amount | what any arm can have |
| `Some(x)` or `Ok(x)` | what `x` has |
| A name a pattern opens out of an `Option` or `Result`, `Some(amount) -> ...`, or `x?` | what is inside |
| An item read from a list or map made where it is read, such as `Expense.all().sum_by(...)["food"]` | what the list or map was made from |

A choice between an amount of two places and one of three is not known to fit `"USD"`, so it is a warning. A choice between two amounts of four places always has four, so it is the error `E0519`.

**Still not followed**, and so still a warning: an item read from a list or map held in a local (a list is a shared cell that can change in place, through `append` or another name for it), a loop's variable, and the result of calling a function. Round where it is shown, or put `at_most_places` on the field or parameter it comes from.

**Where it runs.** This is the compiler's check, so every command gives it; the programs it now leaves alone run on the interpreter and as a built binary with the same answer.
