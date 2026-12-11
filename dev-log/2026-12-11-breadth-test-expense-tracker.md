### The breadth test's first application: an expense tracker

**Why.** Launch plan, task 3. The floor under the launch is that a visitor can build what they came to build. Six different applications are built from the public documentation alone to find where that fails before a visitor does.

**What was built.** `examples/expense_tracker`, 70 lines: a table with a numbered key, exact decimal amounts, a category, a page with a total and a total per category, a form that adds an expense. `examples_gallery` runs it as a visitor would: copy, plan and apply the migration, serve, post expenses, read the page.

**What it found** ([`docs/launch/breadth-test.md`](../docs/launch/breadth-test.md)).
1. A query cannot filter or group by a column whose type is a set of variants (stored as JSON). The most common column to filter by.
2. A form cannot have a `Decimal` field.
3. `parse_decimal()` is not on the decimal reference page.
4. No type for a calendar date, and no page that says so.
5. A refused form loses what the person typed.

Each was refused with a message that said what was wrong on the first read; nothing failed silently. None is fixed in this change: the breadth test records first, and the fixes follow in the plan's order, 1 and 2 before any outside tester.

**Tested.** The gallery test: rows numbered 1 and 2, an amount that is not a number answered by the program, an empty name refused by its rule, the total 60.50 and each category's total.

**Not tested.** Editing or deleting an expense; more than one user; a compiled build.
