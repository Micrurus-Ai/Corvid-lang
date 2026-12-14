### A saved form is not sent twice

**Why.** The book's form example answered a `POST` with the page itself. A person who reloads then sends the form again, and the save runs twice. The second AI tester (2026-12-13) reported it (market readiness item 133).

**What was measured.** In headless Chromium against `corvid serve`, submitting a form and reloading once: a route that answers `ui.page` had the form sent twice and showed `/save` in the address bar; a route that answers `ui.redirect_page` had it sent once and showed the destination, and Back returned to the form. So the language could already do it, and the book showed the unsafe way.

**What this change does (slice 1 of the proposal).**
- The browser chapter's save route answers `ui.redirect_page`, and a paragraph under the example says why, and which forms need it.
- `the_books_saved_form_is_not_sent_twice` takes the example's two files from the chapter itself, serves them and posts the form: the term is saved, and the answer moves the browser on to a plain `GET` and holds no form.
- The proposal, `docs/proposals/a-saved-form-is-not-sent-twice.md`, decides the rest: `redirect_to("GET /search", body)`, a destination the compiler checks as it checks `form_for`'s target, and then a real `303`.

**Found while doing this.**
- The same example did not serve as printed: it had no `traces:` line, which a program with a `server` must have. The new test found it on its first run; the example now says `traces: none`. A reader who copied it got a compile error.
- Five more examples in the browser chapter show a `server` with no `traces:` line. They are `corvid-fragment` blocks, which nothing compiles. To be filed on the readiness list with the next list update: either each is a whole program and is held by a test, or it is visibly a part.

**Decisions.** In the proposal. Not every form is redirected automatically, because many routes answer a form with the result itself and only the author knows which posts changed something.

**Tested.** The new test, which failed first on the missing `traces:` line and passes now. The browser measurement above, by hand.

**Not tested.** No test reloads a browser in CI; the measurement is recorded in the proposal. Other browsers were not measured.

**Slip.** A shell heredoc again halved the backslashes in a script that edited the test, the third time today. Repaired with the edit tool before the next run.
