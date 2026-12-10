### A value a range refuses is described in words

**Why.** The dry run of the outsider brief (market readiness item 62). A person who left a name empty was shown "form param `customer`: `` is not a value len_between(1, 80)". That is the source's spelling. The person at the form has never seen the source, and neither has the caller of a route.

**What changed.**
- `Refinement::in_words(measured)` in `corvid-ast` words a range by what it measures: "a number between 1 and 99", "text of 1 to 80 characters", "a list of 1 to 2 items", with "exactly", "at most" and the singular where they apply.
- `corvid_public_json::refinement_violation`, the one place every decoder reports a refused refinement, uses it for `expected`. So a JSON body, a form, a query, a path, an action's input and `T.from_json` all change together, on `corvid serve` and in a built server.
- A field left empty is called "an empty value", where two backticks with nothing between them said nothing.
- A list of one is "a list of 1 item".

**Decisions.**
- *The author still reads the source's spelling.* "`Search.limit` must be between(1, 50), but this value is 500" is shown to the person who wrote `between(1, 50)`, next to it, and is unchanged. Only what is sent to whoever supplied the value changed.
- *One wording, not a second message field.* A separate `message` beside `detail` was considered. It would have needed the request-text path and the built server's decoder to carry a new structured field. Changing the one `expected` wording reaches every tier with no new shape, and the failure page already shows `detail`.
- *Considered "customer must be 1 to 80 characters long".* It reads best for one form field, but the same words must serve a JSON path (`lines[0].quantity`), where "expected ..., found ..." is the established shape. The author's own sentence belongs to `else` on a range, filed as 62a.
- Three tiers: the backend's refinement is the one definition; the form's failure page shows its words with no code in the app; an assistant whose call to an action is refused reads the same words.

**Proof.**
- `corvid-ast`: `a_range_is_worded_by_what_it_measures`.
- `corvid-public-json`: `a_refused_text_is_worded_for_the_person_who_sent_it`.
- `serve_refusals_in_words` with a real `corvid serve`: an empty form field, the failure page a browser gets, a number out of range, a list too long in a query, and a JSON body.
- Updated to the new words: `serve_public_json`, `typed_json_e2e`, the decoder's and the interpreter's JSON tests, and the native parity test `typed_json`.

**Found while working.** A model's reply and a tool's result are decoded by the interpreter's own JSON form (`corvid_vm::conv`), which words a refused refinement itself and still quotes the source. Filed as 62b.

**Not tested here.** The new serve test was not run against the old code; the dry-run notes record the old words. The native parity test and the built-server route tests were not run locally; CI runs them.
