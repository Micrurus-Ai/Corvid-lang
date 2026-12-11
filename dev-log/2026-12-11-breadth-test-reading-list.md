### The breadth test's second application: a reading list with summaries

**What was built.** `examples/reading_summaries`, 85 lines: books in a numbered table, a prompt that returns a typed record (a sentence and a verdict), a page that lists and searches them, a form that adds a book and one that marks it finished. It runs with no key: one book has a recorded answer, and any other is kept as "not summarised yet" through `try ... else`, the fallback made to work offline earlier the same day. The gallery test runs it.

**What it found** ([`docs/launch/breadth-test.md`](../docs/launch/breadth-test.md), findings 6 to 9).
- No conditional expression, and the syntax chapter does not say a chosen value is written with `match`.
- Text put into a prompt is quoted for the author, so quotes written around a placeholder double; nothing warns.
- Search is case-sensitive with no documented way to ignore case.
- Every route rebuilds the page by hand, as the chapter's own example does.

None is fixed here; the breadth test records first.

**Tested.** The gallery test: a recorded book's sentence and verdict in their columns, an unrecorded book kept, a book marked finished, a missing book reported, the count of unread books, and search by title.

**Not tested.** A live model; deleting a book; more books than fit a page.
