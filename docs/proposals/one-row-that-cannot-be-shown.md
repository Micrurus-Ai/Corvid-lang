# One row that cannot be shown

Readiness item 235, from a tester of 0.2.6, after item 227 ([an amount the page cannot show](an-amount-the-page-cannot-show.md)).

## What happened

A page that lists invoices formats each amount with `format_currency`. One stored amount had more places than the currency shows, so formatting it stopped, and the whole page answered `500` to everyone. Since #1227 and #1304 the compiler warns where an amount may not fit, and `at_most_places` refuses `1.005` where it arrives. But a value stored before the rule, a rule added later, or any other fault in one row's drawing (a division by zero, an index past the end, a field rule a computed value breaks) still takes the page from every person who opens it, far from its cause.

## The decision

**A list is drawn one row at a time when the page says so, with `show_each`.** Each row is drawn by a `calc`. A row whose drawing stops is replaced, where it stands, by Corvid's own mark, "This row could not be shown.", and the rest of the page is drawn and answered `200`. The failure is recorded in the run's trace and written to the server's log, with the row's place in the list, the calc that draws it, and the sentence the stop gave. Every other list still fails whole, as today.

```corvid
import "std:ui" as ui
import "std:ui" use View

table Invoice in billing:
    key id: Int numbered
    customer: String
    amount: Decimal

calc invoice_row(i: Invoice) -> List<View>:
    return [ui.inline_text(i.customer), ui.inline_text(i.amount.format_currency("USD", "en-US"))]

agent invoices_page() -> String:
    rows = Invoice.all().take(200).show_each(invoice_row)
    return ui.page("Invoices", [ui.h1("Invoices"), ui.table("Invoices", ["Customer", "Amount"], rows)])
```

With three invoices, one of them `1.005`, the page answers `200`. The table has the two rows it could draw, and in place of the third a row whose one cell spans the table and says "This row could not be shown." The trace of the run holds a `row_not_shown` event; the server's standard error has one line.

### What `show_each` is

`items.show_each(draw)` on a `List<T>`, where `draw` names a `calc` taking a `T` and giving a `View` or a `List<View>` (a table's row). It gives a list of what `draw` gave, one per item, in order: what `map` gives, except that an item whose drawing stopped is given the mark in its place.

- **Only a `calc`.** A calc only computes: no tool, prompt, table write, approval or anything outside the program. So a row that stops halfway has changed nothing, there is nothing to undo, and drawing it again (a replay) stops the same way. That is why catching a stop is safe here and nowhere else: `try` still catches only outages, and a fault in an agent's body still stops its run.
- **Only a `View` or a `List<View>`.** The mark is a view Corvid draws, so the developer cannot replace it with nothing. Data that is not drawn is not given to `show_each`, so a fault in computing data (a total, an action's answer) is never hidden.
- **The mark.** A `View` given as `<span data-corvid-row-not-shown role="note">This row could not be shown.</span>`; as a table's row, a list holding that one view, which `ui.table` draws as one cell spanning every column. The words are text in the page, so a screen reader reads them in the row's place, and a person sees exactly which row is missing and where. The mark never holds the failure's sentence or any of the row's values.
- **What is caught.** A fault in the row's own computation: arithmetic, an amount that does not fit, an index or a map key that is not there, a value its rule refuses, text that cannot be split. Not a step or cost limit, a person's stop, or an engine that does not run a construct yet: those still fail the page, because they are not this row's.

### What is recorded

- **The trace**: a host event `row_not_shown` with `position` (from 1), `of` (how many items), `calc` (the drawing calc's name) and `reason` (the stop's sentence). It is dispatch metadata, so replay passes over it and draws the same mark.
- **The server's log**: one line on standard error, ``corvid: row 2 of 3 could not be shown by `invoice_row`: <sentence>``.
- The sentence is the one a whole-page failure wrote to the server's log before. It goes only to the log and the trace, never to the page.
- **Not yet: the row's key.** When the item is a table's row, its key finds it where a place in a list may not (the list is sorted, or changes). The compiled program does not yet carry which columns are a table's key outside its table operations, so the record says the place alone; slice 3 adds the key (`"key": {"id": "7"}` in the event, `(key id=7)` in the line). The record already has room for it (`RowNotShown::key`).

### Does this hide data loss?

No, in three ways. The person sees a marked row in the missing row's place, not a shorter list. The operator has the failure in the log and the trace, with the row's place and why it stopped. And `show_each` is written by the developer in source, so a page that lists balances or doses and must never show part of a list keeps failing whole by not writing it.

### Every list, or a declared one?

A declared one. Whether a page may show part of a list when one row cannot be drawn is a decision with a consequence for the person reading it (a statement that leaves out a line can mislead), so under "no hidden defaults" it is written in the source and never taken by silence. Making every list do it would also change what existing programs do: a `for` loop in an agent that stopped would go on, past effects and into the next item. `show_each` is new, so no existing program changes meaning.

### What an assistant reading the same list is given

An assistant reads the application through its actions, which answer typed values, not drawn views. The invoice that cannot be formatted is still a `Decimal` of `1.005`, which goes into JSON exactly, so an assistant reading the invoices through an action gets every row, including the one the page could not draw, and can tell the person or fix it through a declared action. Nothing is hidden from the assistant and nothing needs a note: the fault is in the drawing, which an assistant never receives. An action that answers drawn views (rare) answers the mark's words in that row's place, as the page does.

## Across the three tiers

- **Interface**: the page stays up for everyone; the person sees which row is missing; the mark is accessible with no work by the developer.
- **Backend**: the failure is recorded once, with the row's place, in the trace every other step of the run is in.
- **AI**: an assistant reads typed rows and is never given the stop; an assistant asked "why is invoice 7 missing from the page" can read the trace event.

## Native code

A built server draws its pages in native code, so the same program must give the same page there. Native code today ends a request on a stop in pure code (`corvid_runtime_fail`, `corvid_list_bounds_error`, the decimal and text entry points through `stop_program`), so the built server answers `500`. The native half, for the session that owns native code:

1. `show_each` is lowered as the loop `map` is (`list_transform_loop`), with the call of the calc in a held scope: a runtime entry `corvid_row_scope_begin` / `corvid_row_scope_end` around each call turns every stop in pure code into a held failure, as a library's catalog call does today (`fail_stop` with `LibraryStop::Error`, library failures LF-3).
2. The calc, and every calc it reaches, is compiled with the slot tests a library's code gets after each operation that can stop, so a held stop unwinds through their early returns with the reference counts exact (no `longjmp`).
3. After each call the loop tests the slot. On a held stop it takes it and calls one runtime entry, `corvid_row_not_shown(position, of, calc, key_json, sentence)`, which writes the trace event and the log line through `corvid_runtime::row_not_shown`, the one function the interpreter calls, and returns the mark from the one constant both engines use.
4. Until that lands, `corvid build` refuses a program that calls `show_each`, by name ("program calls `show_each` on `List<Invoice>`, which native code does not run yet"), and never draws a different page. The both-servers test holds that refusal and compares the two servers' pages as soon as the build succeeds.

## Alternatives

- **Keep failing whole.** One stored value takes the page from everyone, and the person who stored it is rarely the one who sees the `500`. Refused: it is item 235.
- **Every list isolates its rows.** No declaration, and every page benefits. But a `for` loop in an agent may have done things before the row stopped, and going on would change what existing programs do; and showing part of a list is a decision the author must make. Refused.
- **`try draw(e) else fallback`.** `try` catches outages only, on purpose (recoverable failures): widening it to faults changes what existing `try` code does, and lets an author write an empty fallback, hiding the row. Refused.
- **A `ui.table_of(caption, columns, items, draw)` in `std:ui`.** Reads well, but `std:ui` is ordinary Corvid and cannot take a list of any type; and a stop must be caught where each row is computed, which a function called after the rows exist cannot do. `show_each` gives rows that every list view in `std:ui` already takes.
- **Show the extra digits, or round.** Fixes one cause and hides a wrong value (item 227's alternatives). Every other fault in a row would still take the page.

## Stability

A new method; no existing program changes meaning. A page that does not call `show_each` fails whole as before. `ui.table` draws a row holding only the mark as one cell spanning the table; no other row changes.

## Slices

1. `show_each` in the checker (a calc giving `View` or `List<View>`, errors `E0745` and `E0746`), the interpreter, the mark, the trace event and the log line, and `ui.table`'s spanning cell; the expense tracker draws its rows with it; a test that runs a page with three rows, one of which cannot be formatted, on `corvid serve` (answered `200`, two rows and the mark, the trace event with its place and reason, the log line) and that holds the built server's refusal by name. *Built; runs on the interpreter, native is open.*
2. The native half, as above, by the session that owns native code; the test's built-server case then compares the page and the log with `corvid serve`. *Built 2026-12-25. As built: the row's function opens and closes the scope and gives the mark itself, and closing the scope records the stop, so no `corvid_row_not_shown` entry was needed (see the dev-log entry `2026-12-25-a-built-server-marks-a-row-it-cannot-show.md`).*
3. The row's key in the record, when the item is a table's row: the compiled program carries each table's key columns where both engines can read them, and `RowNotShown::key` is filled.
4. Widen `show_each` to a lambda that only computes (`items.show_each(i -> invoice_row(i, locale))`), so a row can be drawn with values from around it. Needs the checker to tell a lambda that only computes, which it does not yet.

## Out of scope

A list drawn in the browser from a live subscription (`for row in ui.live(...)`): its rows are drawn by the browser, not the server, and a row that cannot be read is a separate question for the browser's own list.
