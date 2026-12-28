# Three pages say what the testers had to find out

Readiness item 711, the parts that are a gap in a page. Each cost a tester of the 2026-12-27 round minutes with a correct program in front of them.

**Reproduced, with a `corvid` from the shared build of 2026-12-27.**

- *A column's type.* `copies: String` changed to `copies: Int` and planned: `refused: table `Shelf`: column `copies` changes from `String` to `Int`, which does not convert every stored value exactly; add a new column, fill it from this one, then retire this one`. The advice is right, and no page showed the middle step: how a program fills the rows that exist.
- *A table across files.* `public table Shelf` is refused with a clear error; the modules chapter listed what `public` applies to and did not say a table is never one of them.
- *A refused field rule and `try ... else`.* `seat = try make(99) else Seat(1)`, where `make` builds `Seat(99)` and `row` is `between(1, 40)`, stops the run: ``error: `Seat.row`: Write a number between 1 and 40 (this value is 99, which `between(1, 40)` refuses)``. The errors chapter said a bug still stops the run and did not say a broken rule is one.

**What changed.**

- `docs/reference/tables.md`, "Changing a column's type": the refusal as printed, then the three steps, each run before it was written. The fill step is a whole program the book test compiles. Run against a table of two rows, `"3"` and `"many"`, it printed `1 filled; still to fill: Read next (many)`; the migration that makes the new column required failed while that row had no value and applied once it had one; a last migration renamed `copy_count` back to `copies`.
- `docs/book/20-tables.md`: one line under "When the table changes" that points there.
- `docs/book/06-modules.md`: a table is private to its file, and another file reaches its rows through a `public agent`.
- `docs/book/12-errors.md`: a value that breaks its field's rule is not caught by `try ... else`; ask the rule first.

**Decisions.**

- *The fill is the program's, not a command's.* A `corvid migrate fill` would have to decide what a value that does not convert becomes, and that is the author's decision. The page shows an agent that leaves such a row alone and lists it.
- *The example keeps the old column until the end.* Retiring it in the same migration that adds the new one would drop the values before anything read them.

**Found and reported, not filed here.** While a row still has no value, the migration that makes the column required fails in the database's words: ``cannot execute migration `003_change_shelf.sql`: NOT NULL constraint failed: Shelf__corvid_rebuild.copy_count: Error code 1299: constraint failed``. It names a table the author never wrote and not the row to fill.

**Tested.** The steps on the page, by hand, on SQLite, with the interpreter. The book test (`book_snippets_compile`), which compiles the new program: see the pull request for its result.

**Not tested.** The steps on Postgres. The links were read, not followed by a tool.
