# One row that cannot be shown no longer takes the page

A page that lists rows can now draw them one at a time, so a row that cannot be drawn is marked and the rest of the page is still answered.

```corvid
import "std:ui" as ui
import "std:ui" use View

calc expense_row(e: Expense) -> List<View>:
    return [ui.inline_text(e.what), ui.inline_text(e.amount.format_currency("USD", "en-US"))]

agent page() -> String:
    rows = Expense.all().take(200).show_each(expense_row)
    return ui.page("Expenses", [ui.table("Expenses", ["What", "Amount"], rows)])
```

If one stored amount is `1.005`, formatting it as dollars stops, because formatting never rounds. Before, the whole page answered `500` to everyone. With `show_each`:

- the page answers `200`, with every other row drawn;
- the row that stopped is replaced, where it stands, by "This row could not be shown." in one cell across the table, which a screen reader reads in the row's place;
- the run's trace has a `row_not_shown` event with the row's place (`position`, `of`), the calc and why it stopped, and the server's log has one line: ``corvid: row 2 of 3 could not be shown by `expense_row`: ...``;
- the person is never shown the value or the reason.

What to know:

- **Only where you write it.** A list drawn with `for` or `map` still fails whole. Whether a page may show part of a list is your decision, so Corvid never makes it for you.
- **Only a calc, by name.** A calc only computes, so a row that stopped changed nothing and drawing it again stops the same way. An agent or a lambda is refused (`E0745`). A lambda that only computes is planned.
- **Only drawn rows.** The calc gives a `View`, or a table's row (`List<View>`); anything else is refused (`E0746`). Use `map` for values that are not drawn, so a fault in data is never hidden.
- **What is caught**: a fault in the row's own computation, such as arithmetic, an amount that does not fit, an index or a map key that is not there, or a value its rule refuses. A step or cost limit, a person's stop, or an outage still stops the page.
- **An assistant** reads your actions' typed values, not the page, so it is given every row, including the one the page could not draw.
- **Where it runs**: `corvid serve` and `corvid run`. A built server refuses the program by naming `show_each` until native code runs it.
