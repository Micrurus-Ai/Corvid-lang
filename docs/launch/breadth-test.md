# The breadth test

[Launch plan](launch-plan.md), task 3. Six small applications, each built from the public documentation alone, each using different parts of the language. The question is the one a visitor will ask: can I build what I came to build?

For each application: what worked, what stopped me, what was missing, and what the documentation got wrong. A finding is fixed, or the documentation says plainly that the thing is not built. The applications live in `examples/`, run by a test.

Built with Corvid 0.2.2 at `main`.

| Application | State | Findings |
|---|---|---|
| Expense tracker | Works, with two workarounds | 5 |
| Task board with an assistant | Not started | |
| Reading list with summaries | Works | 4 |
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

## 2. Reading list with summaries

[`examples/reading_summaries`](../../examples/reading_summaries/src/main.cor), 85 lines: a table of books with a numbered key, a prompt that returns a typed record (a sentence and a verdict), a page that lists and searches the books and counts what is still to read, a form that adds a book and one that marks it finished.

**What worked, first time.** The prompt's typed answer stored as two columns; a book with no recorded answer kept as "not summarised yet" through `try ... else`, with the missing question and the line to paste printed on the server's log; `contains` on a column as a search; `not b.finished` as a query; `count()`; rebuilding a row with one field changed and saving it; a `Bool` column and an `Option` column.

**What stopped me.**

6. **There is no conditional expression.** `state = if book.finished: "finished" else: "to read"` does not parse ("found the keyword `if`, expected an expression"). The syntax chapter shows `if` as a statement and does not say that a value chosen by a condition is written with `match`, which works on `true` and `false`. A Python or TypeScript developer reaches for this in the first hour.
7. **Text put into a prompt is quoted for you, and my own quotes doubled.** I wrote `what is "{title}" by {author} about`; the model was asked `what is ""Dune"" by "Frank Herbert" about`. Nothing warned me, and the recorded answer I had written for the question I thought I was asking never matched. The missing-answer message showed the real question, which is how I found it. *A placeholder already inside quotes could be a warning.*

**What was missing.**

8. **Search is case-sensitive, and I found no way to ignore case.** Searching for "eliot" does not find George Eliot. The tables reference says a function on a column is refused inside a query, which rules out lowering the column first (I did not try it), and it does not mention case.

**What was rough.**

9. **The page is rebuilt by hand in every route.** Four routes each end by listing the books again, with the same query written four times. A helper is possible; the chapter's own example has the same shape, so a newcomer will copy it.

**Not tried.** A live model. Deleting a book. More books than one page.
