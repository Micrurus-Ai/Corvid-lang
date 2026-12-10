### The book has a chapter on tables

**Why.** The dry run of the outsider brief (market readiness item 63). The README's first example declares a table, and the book it sends the reader to explained tables nowhere. The only prose on storing data outside the reference was `docs/guides/persistence.md`, which said tables did not exist yet.

**What changed.**
- `docs/book/20-tables.md`: say where the data lives, declare a table, the four row operations and their conflicts, queries, creating the table with `corvid migrate plan` and `up`, running it, changing a table, forgetting to migrate, and `atomic:`. It ends with pointers into the reference.
- It is linked from the quickstart's last line and the book's contents, and "After the book" now points at the tables reference.
- The chapter joined the book's snippet test, so its program is compiled on every change.

**Found while working.** `docs/guides/persistence.md` opened by saying data reaches a database only through host tools and that a source-level surface was "post-v1.0". Tables have shipped. The guide now opens by pointing at tables, and the false sentence is replaced. The rest of the guide (the migration command, the host-tool path) is accurate and is left.

**Decisions.**
- *One program, run for real.* The chapter's outputs are what `corvid migrate plan`, `corvid migrate up` and two `corvid run`s printed for the program shown, including the second run, where the row from the first is still there.
- *Numbered 20, not inserted earlier.* Chapters link to each other by file name, and renumbering would break outside links. The quickstart's last line carries the reader to it.
- *It does not quote `corvid migrate up`'s output.* Its first line is changing in another pull request.
- Three tiers: the chapter says once that a field's rule checks a form, a JSON request and an assistant's call alike, and points to browser views for the form.

**Proof.** `book_snippets_compile` compiles the chapter's program. It passes with the chapter listed. It was not run with the file absent.

**Not tested here.** The fragments in the chapter are not compiled (the snippet test skips fragments); each is copied from the full program or the reference. Links were checked by hand.
