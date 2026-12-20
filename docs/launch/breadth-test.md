# The breadth test

[Launch plan](launch-plan.md), task 3. Six small applications, each built from the public documentation alone, each using different parts of the language. The question is the one a visitor will ask: can I build what I came to build?

For each application: what worked, what stopped me, what was missing, and what the documentation got wrong. A finding is fixed, or the documentation says plainly that the thing is not built. The applications live in `examples/`, run by a test.

Built with Corvid 0.2.2 at `main`.

| Application | State | Findings |
|---|---|---|
| Expense tracker | Works, with two workarounds | 5 |
| Task board with an assistant | Works as `corvid new board` makes it; cannot add a card | 6 |
| Reading list with summaries | Works | 4 |
| Room bookings | Works, with one workaround | 4 |
| Notes with questions answered from them | Works with a model; cannot run without one | 5 |
| A small API with background work | Works; found a schedule that never runs | 3 |

## 1. Expense tracker

[`examples/expense_tracker`](../../examples/expense_tracker/src/main.cor), 70 lines: a table with a numbered key, an amount in exact decimals, a category, a page listing the expenses with a total and a total per category, and a form that adds one.

**What worked, first time.** The table and its migration; `Expense.add(...)` numbering the rows; `Decimal` arithmetic and `sum` keeping the cents exact (12.50 + 48.00 is 60.50); `format_currency`; the category as a choice in the form; an empty field refused with the field named; the rows still there after a restart. The compiler's messages for the three things below each said what was wrong on the first read.

**What stopped me.**

1. **A form cannot have a `Decimal` field.** `form_for` refuses a record with one: "a form cannot show yet; form fields are String, Int, Float, Bool or a type of plain variants". An expense form has an amount. The way round is a `String` field and `parse_decimal()` in the route, which works and loses the form's own checking of the field. *A money field in a form is the first thing a business application needs.* **Fixed 2026-12-11:** a form draws a control for a `Decimal` and for an `Instant`, and both examples now declare the field with its real type. An `Instant` is still typed with its offset; a date and time picker is on the list (item 112).
2. **A column whose type is a set of variants cannot be filtered or grouped.** `Expense.where(e -> e.category == Food)` and `sum_by(e -> e.category, ...)` are both refused: "column `category` is stored as JSON, so the database cannot compare it". A status, a category or a priority is the most natural column to filter by. The way round is to read the rows and add them up in the program, which reads the whole table for each category. *This is the finding that matters most: nearly every application has such a column.* **Fixed 2026-12-11:** a choice of plain options can be filtered (`==`, `!=`, `contains`), grouped (`count_by`, `sum_by`) and named in a `unique` rule, with the stored form unchanged; the example now totals each category in one query. See [the proposal](../proposals/filter-and-group-by-a-choice-column.md).

**What was missing from the documentation.**

3. **`parse_decimal()` is not on the decimal reference page.** Its conversions table lists `to_decimal` on `Int` and `Float` and nothing that reads text. I found it by guessing the name. **Fixed 2026-12-11:** it is in the conversions table.
4. **No date without a time.** An expense has a day. The time reference covers instants, durations and time zones; I found no type for a calendar date, and no page that says there is none. *The time reference now says so, under "Not built yet".*

**What was rough.**

5. **A refused form loses what the person typed.** The browser is shown a page that says "Bad Request", the reason, and a link back. The reason is clear; the form is gone and so are the other fields. (Known already, and still true here: the form's labels are the raw field names, and a text field whose rule refuses an empty value is not marked as required: market readiness, item 96.)

**Not tried.** Editing or deleting an expense. More than one user. Anything in a compiled build: tables run on the interpreter.

## 2. Reading list with summaries

[`examples/reading_summaries`](../../examples/reading_summaries/src/main.cor), 85 lines: a table of books with a numbered key, a prompt that returns a typed record (a sentence and a verdict), a page that lists and searches the books and counts what is still to read, a form that adds a book and one that marks it finished.

**What worked, first time.** The prompt's typed answer stored as two columns; a book with no recorded answer kept as "not summarised yet" through `try ... else`, with the missing question and the line to paste printed on the server's log; `contains` on a column as a search; `not b.finished` as a query; `count()`; rebuilding a row with one field changed and saving it; a `Bool` column and an `Option` column.

**What stopped me.**

6. **There is no conditional expression.** `state = if book.finished: "finished" else: "to read"` does not parse ("found the keyword `if`, expected an expression"). The syntax chapter shows `if` as a statement and does not say that a value chosen by a condition is written with `match`, which works on `true` and `false`. A Python or TypeScript developer reaches for this in the first hour. **Fixed 2026-12-11:** `state = "finished" if book.finished else "to read"`. A chain is not compiled yet (market readiness, item 115).
7. **Text put into a prompt is quoted for you, and my own quotes doubled.** I wrote `what is "{title}" by {author} about`; the model was asked `what is ""Dune"" by "Frank Herbert" about`. Nothing warned me, and the recorded answer I had written for the question I thought I was asking never matched. The missing-answer message showed the real question, which is how I found it. *A placeholder already inside quotes could be a warning.* *The prompts chapter now says a `String` placeholder is written in quotes and to add none; the warning is not built.*

**What was missing.**

8. **Search is case-sensitive, and I found no way to ignore case.** Searching for "eliot" does not find George Eliot. The tables reference says a function on a column is refused inside a query, which rules out lowering the column first (I did not try it), and it does not mention case. *The tables reference now says so, with the way round.*

**What was rough.**

9. **The page is rebuilt by hand in every route.** Four routes each end by listing the books again, with the same query written four times. A helper is possible; the chapter's own example has the same shape, so a newcomer will copy it.

**Not tried.** A live model. Deleting a book. More books than one page.

## 3. Room bookings

[`examples/room_bookings`](../../examples/room_bookings/src/main.cor), 58 lines: bookings in a numbered table with an `Instant` column and a rule that no two rows share a room and a moment; a page listing what is coming up, in Berlin time; a form that books.

**What worked, first time.** An `Instant` column, compared with the clock in a query; `unique room, starts`, with `add` returning the booking that holds the slot; a clash refused when the two times were written with different offsets (`09:00+02:00` and `07:00Z`); `in_zone` giving the right local hour on the day before the clocks change; the planner adding an index for the query and a unique index for the rule, unasked; a past booking left out of the list.

**What stopped me.**

10. **A form cannot have an `Instant` field,** for the same reason it cannot have a `Decimal` (finding 1): the time arrives as text and is read with `parse_instant()`. The person must type `2030-03-30T09:00:00+02:00`. The browser has a date-and-time control; nothing here reaches it. (The message says "a Instant".) **Fixed 2026-12-11:** a form draws a control for a `Decimal` and for an `Instant`, and both examples now declare the field with its real type. An `Instant` is still typed with its offset; a date and time picker is on the list (item 112).
11. **A write's result forgets what can refuse it when it is passed on.** `match Booking.add(...)` in place needs only `Ok` and `Err(Taken(holder))`. Handed to another agent as `Result<Booking, Conflict<Booking>>`, the same `match` is "non-exhaustive: missing `Err(_)`", so the program carries an arm for a refusal that cannot happen.

**What was missing.**

12. **No way to write a time for a person.** Money has `format_currency`; a time has `to_string()` in RFC 3339 and the separate fields. I padded the month, day, hour and minute by hand. *The time reference now says so, under "Not built yet".*

**What the documentation got wrong.**

13. **The time reference says table columns of these types are still to come** ("wait for B09 to map their storage"). An `Instant` column works, and the tables reference documents it. **Fixed 2026-12-11:** the sentence now points to the tables reference.

**Not tried.** Sign-in, so that a booking belongs to the person who made it. Cancelling. Time zones chosen by the person. Two requests at the same instant.

## 4. Task board with an assistant

Not written by me: this is the project `corvid new board` creates (100 lines), which is what a visitor is given and what the launch demo is to be built on. I ran it as a visitor would and then acted as its assistant.

**What worked.** Signed in on this computer with `--dev-sign-in`, the page shows the cards in their columns with a button for each move. Pressing one moves the card and returns to the board. Then, as an assistant on the same session:

- `tools/list` on `/mcp` offers `move_card` and `list_cards`, each with the description the source gives it and its typed input.
- `list_cards` returns the cards as typed data.
- `move_card` does not run: it answers that it waits for the person, with where to confirm.
- The person confirms, and the card is in its new column on the page.

Nothing was written for the assistant beyond one line on each action (`assistants: confirm "..."`, `assistants: allow "..."`). This is the claim the front page makes, and it holds.

**What stopped me, or would stop a visitor.**

14. **The steps `corvid new board` prints end in a command that fails.** Its last line is `corvid serve src/main.cor`, which stops: "missing OAuth client id for provider `google`". The error does say to add `--dev-sign-in`, and the project's README has the right command; the printed steps do not. **Fixed 2026-12-11:** the printed steps end in `corvid serve --dev-sign-in` and the address to sign in at, and a test runs every printed step.
15. **Signed out, the page is a dead end.** A browser is shown "Unauthorized, authentication required" and a link "Back" that leads to the same page. Nothing says where to sign in. (Market readiness, item 109.) **Fixed 2026-12-11:** a signed-out browser is sent to the app's sign-in, which is the local sign-in page under `--dev-sign-in`.
16. **The board cannot add a card.** It is seeded with two by running the program once, with their numbers written in the source. A task board a person cannot add a task to is not one they will keep open. The demo's first beat (a goal becomes cards) needs this, and the numbered key now makes it one line. **Fixed 2026-12-11:** the starter has an `add_card` action and an editor's form for it, and the table numbers the cards.

**What was rough.**

17. **A plain choice is long in JSON.** To say "Done", an assistant or any program calling the action sends `{"tag": "variant", "type": "Column", "variant": "Done", "fields": []}`. A form sends `Done`.
18. **The activity list under the board was empty in the page I fetched** after a move and after an assistant's request. It may be filled by the page's script, which I did not run; I could not tell from the HTML whether it works.

**What the documentation does.**

19. **Two spellings for a set of options.** The types chapter opens with `choice`; other pages and my first three applications use the older `type` with `|`. Both work. I used the old one for three applications before the board showed me the new one. **Fixed 2026-12-11** in what a reader sees: the examples, the book and the reference use `choice` throughout. The older spelling still compiles; a deprecation with an automatic rewrite is not built.

**Not tried.** Dragging a card, which needs a browser. A second person signed in at once. A real assistant; I sent its requests by hand.

## 5. Notes with answers

[`examples/notes_with_answers`](../../examples/notes_with_answers/src/main.cor), 49 lines: a `grounded` table of notes, a prompt that answers a question from the notes that mention a word and `cites` them strictly, a page to keep notes, and a route that returns the answer with its sources.

**What worked, first time.** The whole program compiled on the first try. With a model, the answer comes back as `{"value": ..., "sources": [...]}` naming `Note[1]`, the note it quoted, and not the note it did not use. A question about a word no note has is answered by the program. A row read from a `grounded` table was grounded with no further work.

**What stopped me.**

20. *Fixed 2026-12-11: a grounded value inside a prompt's argument is shown to the model as the value it holds, on both tiers, so the question no longer changes from run to run. The example now ships one recorded answer.* **An answer cannot be recorded for a prompt that reads a grounded table, so this application cannot run without a key.** The question the prompt asks includes each note's provenance, with the millisecond it was read: `{"sources":[{"kind":"retrieval","name":"Note[1]","timestamp_ms":1797014495197}],"value":{...}}`. That number is different on every request. I pasted the exact line the missing-answer message told me to paste, asked again, and was told again that no answer was recorded. *This is a bug, not a gap: the message tells the author to do something that cannot work.*
21. *Fixed 2026-12-11, with 20.* **The model is sent that provenance.** The source names and timestamps are part of the prompt's text, so the model reads, and is billed for, bookkeeping it has no use for.
22. **An answer that quotes nothing cannot be handled.** When the model's reply does not use the notes, the request ends in HTTP 500: "citation verification failed". `try ... else` around the call does not catch it, though it catches a model that is down. An application that asks questions of documents will meet this on ordinary days. **Fixed 2026-12-11** for `corvid run` and `corvid serve`: it is a model failure that `try ... else` catches. A compiled program does the same since 2026-12-20 (market readiness, item 114).

**What was missing.**

23. **The program cannot read an answer's sources.** They reach a caller as JSON. I found no way to write "from note 1" on a page: the grounded chapter lists the methods that would do it under "Planned", and in the same chapter says one of them (`unwrap_discarding_sources()`) exists. The chapter's contradiction is fixed; reading the sources is market readiness item 117.

**What was rough.**

24. **The answer is JSON and the rest is pages.** Because of 23, asking is a link that returns JSON while keeping a note is a form that returns a page.

**Not tried.** A real model. Search by meaning, which needs an embedding model. Streaming the answer.

## 6. Text statistics: an API, a Python library, a scheduled job

[`examples/text_statistics`](../../examples/text_statistics/src/main.cor), 58 lines: a JSON API over two numbered tables, statistics computed by Python's `statistics` module through a typed import, and a job scheduled every minute that stores a rollup.

**What worked, first time.** The Python import: `stats.mean(counts)` and `stats.median(counts)` returned typed `Float`s on the first run, with nothing installed beyond Python. JSON in and out with the row's own type as the response. An empty body refused by the field's rule. The compiler warned, unasked, that a schedule runs only under the scheduler and named the command.

**What stopped me.**

25. *Fixed 2026-12-11: a run that comes due while the scheduler is running is on time and always runs.* **A schedule declared `missed: skip` never runs. This is a wrong result.** With `schedule "* * * * *" ... missed: skip`, I ran `corvid schedule run` across two minute boundaries: the schedule's last-fire time advanced, no job was queued, nothing ran, and nothing was printed. The same schedule with `missed: run once` queued a job on the minute, which ran and stored its rollup. It looks as though the run that is due is itself counted as missed, since the scheduler notices it some milliseconds after the minute. The jobs guide's own example, a daily brief, is declared `missed: skip`. *Seen in two runs with `skip` and one with `run once`; I have not read the scheduler's code.*
26. **A program cannot start background work itself.** A route cannot say "do this later" and answer at once. Jobs start from a `schedule` or from the command line (`corvid jobs enqueue`); the guide says source-level forms come later. "Accept the upload, process it in the background" is the commonest reason an API has jobs at all.

**What was rough.**

27. *Fixed 2026-12-11, with 25: it prints a line when it skips runs.* **The scheduler says nothing when it decides not to run something.** With finding 25, a minute passed in silence. A line per tick that skipped a fire, and why, would have shown the fault at once.

**Not tried.** A job that fails and is retried. The job runner with several workers. A Python library that is not in the standard library.
