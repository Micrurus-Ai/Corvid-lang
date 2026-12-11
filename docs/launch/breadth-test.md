# The breadth test

[Launch plan](launch-plan.md), task 3. Six small applications, each built from the public documentation alone, each using different parts of the language. The question is the one a visitor will ask: can I build what I came to build?

For each application: what worked, what stopped me, what was missing, and what the documentation got wrong. A finding is fixed, or the documentation says plainly that the thing is not built. The applications live in `examples/`, run by a test.

Built with Corvid 0.2.2 at `main`.

| Application | State | Findings |
|---|---|---|
| Expense tracker | Works, with two workarounds | 5 |
| Task board with an assistant | Not started | |
| Reading list with summaries | Not started | |
| Booking page | Not started | |
| Notes with questions answered from them | Not started | |
| A small API with background work | Not started | |

## 1. Expense tracker

[`examples/expense_tracker`](../../examples/expense_tracker/src/main.cor), 70 lines: a table with a numbered key, an amount in exact decimals, a category, a page listing the expenses with a total and a total per category, and a form that adds one.

**What worked, first time.** The table and its migration; `Expense.add(...)` numbering the rows; `Decimal` arithmetic and `sum` keeping the cents exact (12.50 + 48.00 is 60.50); `format_currency`; the category as a choice in the form; an empty field refused with the field named; the rows still there after a restart. The compiler's messages for the three things below each said what was wrong on the first read.

**What stopped me.**

1. **A form cannot have a `Decimal` field.** `form_for` refuses a record with one: "a form cannot show yet; form fields are String, Int, Float, Bool or a type of plain variants". An expense form has an amount. The way round is a `String` field and `parse_decimal()` in the route, which works and loses the form's own checking of the field. *A money field in a form is the first thing a business application needs.*
2. **A column whose type is a set of variants cannot be filtered or grouped.** `Expense.where(e -> e.category == Food)` and `sum_by(e -> e.category, ...)` are both refused: "column `category` is stored as JSON, so the database cannot compare it". A status, a category or a priority is the most natural column to filter by. The way round is to read the rows and add them up in the program, which reads the whole table for each category. *This is the finding that matters most: nearly every application has such a column.*

**What was missing from the documentation.**

3. **`parse_decimal()` is not on the decimal reference page.** Its conversions table lists `to_decimal` on `Int` and `Float` and nothing that reads text. I found it by guessing the name.
4. **No date without a time.** An expense has a day. The time reference covers instants, durations and time zones; I found no type for a calendar date, and no page that says there is none.

**What was rough.**

5. **A refused form loses what the person typed.** The browser is shown a page that says "Bad Request", the reason, and a link back. The reason is clear; the form is gone and so are the other fields. (Known already, and still true here: the form's labels are the raw field names, and a text field whose rule refuses an empty value is not marked as required: market readiness, item 96.)

**Not tried.** Editing or deleting an expense. More than one user. Anything in a compiled build: tables run on the interpreter.
