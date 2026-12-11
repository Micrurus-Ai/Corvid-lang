### A query filters and groups by a choice column

**Why.** The breadth test's most important finding: `Expense.where(e -> e.category == Food)` and `sum_by(e -> e.category, ...)` were refused because a choice is stored as JSON. A status or a category is the column nearly every application filters and totals by, and the way round read the whole table once per option.

**What changed.**
- The checker's one rule for "a column the database can compare", read by `where`, `unique` and grouping, now admits a choice whose options carry no values. Nothing else changed: the value was already written as its public JSON text and compared as text, and that text is the same for the same option every time (sorted keys, no spacing).
- A type with an option that carries a value is still refused, and the message now says that is why.
- The expense tracker totals each category with one `sum_by` in place of a loop over the table per category.

**Decisions.**
- *The stored form stays.* Storing the option's name alone would be shorter, but it rewrites every existing column, against the promise that 0.2.x data stays readable. The alternatives are in the [proposal](../docs/proposals/filter-and-group-by-a-choice-column.md).
- *One rule, one exception.* The exception lives in the checker beside the rule, because whether a type's options are plain is known from its declaration, not from the column's kind.
- *`Option` of a choice stays refused for now,* by the existing message, and is filed (item 111) with ordering by declaration order.

**Three tiers.** Backend: the filter and grouping run in the database. Frontend: per-option totals on a page from one query. Assistant: an action that lists rows by status runs one query.

**Tested.** Five tests run `corvid` against a real SQLite database: the filter (`==`, `!=`, a variable, `contains`, an option with no rows), the grouping, a `unique` rule refusing a second row with the option, and the two refusals that stay. The expense tracker's gallery test holds its per-category totals through the new query.

**Not tested.** PostgreSQL: the column is `jsonb` there and compares by value, but no test here runs it. An index on a choice column was not measured.

**Found, by reading the decoder, not by running it.** A stored choice carries its type's name, and the decoder refuses another name, so renaming a choice type looks likely to leave its old rows unreadable. Filed with item 111 to be checked.
