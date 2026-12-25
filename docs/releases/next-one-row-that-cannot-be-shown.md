# A list can be drawn one row at a time

This page is the record the next release's notes copy under "New". It is not a release's notes by itself.

## What is new

`items.show_each(draw)` draws a list one row at a time with a `calc`. A row whose drawing stops, such as an amount with more places than its currency shows, is marked "This row could not be shown." in its place, the rest of the page is drawn and answered `200`, and the stop goes to the run's trace (`row_not_shown`) and the server's log with the row's place. The page never shows the value or the reason.

```corvid
calc expense_row(e: Expense) -> List<View>:
    return [ui.inline_text(e.what), ui.inline_text(e.amount.format_currency("USD", "en-US"))]

agent page() -> String:
    rows = Expense.all().take(200).show_each(expense_row)
    return ui.page("Expenses", [ui.table("Expenses", ["What", "Amount"], rows)])
```

`ui.table` draws a marked row as one cell across the table. The calc must be named (`E0745`) and give a `View` or a table's row, `List<View>` (`E0746`).

It runs on `corvid serve` and `corvid run`. A built server refuses a program that calls `show_each`, by naming it, until native code runs it.

The reasons, and the alternatives that were not chosen, are in [the proposal](../proposals/one-row-that-cannot-be-shown.md).

## Who is affected

No existing program changes: a list drawn any other way still fails the whole page when one row stops. A table row holding only Corvid's mark is new, so no page drew one before.
