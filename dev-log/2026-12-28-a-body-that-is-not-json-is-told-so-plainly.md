# A body that is not JSON is told so in one plain sentence

Readiness item 709, the part two testers of 2026-12-27 met: a body that is not JSON was answered in the JSON reader's own words.

**Reproduced.** With a `corvid` built from `main`'s code for these files, `corvid serve` and a route `POST "/book.json" body Booking`:

| Sent | Answered |
| --- | --- |
| `{name:"Ada"}` | `{"detail":"key must be a string at line 1 column 2","error":"invalid_json"}` |
| `{"name":"Ada",` | `{"detail":"EOF while parsing a value at line 1 column 14","error":"invalid_json"}` |
| `hello` | `{"detail":"expected value at line 1 column 1","error":"invalid_json"}` |
| nothing | `{"detail":"EOF while parsing a value at line 1 column 0","error":"invalid_json"}` |

**The cause.** Four places read a body as JSON, two under `corvid serve` and two in a built server, and each answers `invalid_json` with the reader's error as text (`&error.to_string()`). The reader, `SentJson::read`, returned `serde_json`'s own error, so its text was `serde_json`'s.

**What changed.** `SentJson::read` now returns `NotJson`, which holds where the text stops being JSON and whether it ends early, and is the one place that puts it into words. Its text is the whole sentence for a body, so the four places say it without being edited: none of them was, and the built server's two are the native session's files. `corvid act --json` names what was given itself, so it asks for the words without "The body" (`what()`). `T.from_json` keeps the words a `JsonError` always had, and reads the position from the same place.

**Decisions.**

- *The sentence.* "The body is not JSON: it stops being JSON at line 1, column 2." It says what is wrong first and where second. The reader's reason ("key must be a string", "expected ident") is left out: it names the JSON grammar's parts, and the place is what a person uses. "It ends early" and "nothing was sent" are kept apart from the rest because the fix differs: send the rest, or send something.
- *The position is kept.* A program that sent the text can find the character.
- *One writer, in the reader's own crate.* Wording it in each of the four places would be four copies, two of them in files this change does not edit.

**Not built, reported to the owner as decisions** (the other parts of item 709):

- *An empty number box says "Write a whole number."* The sentence for a blank number is a recorded decision (`one-shape-for-a-refused-input.md`, the row "`Int`, sent `two` or left empty"), held by the form's own check on both servers and by a browser script, and written into the book. Changing it is a change to all of those, not a wording.
- *A number too large for an `Int` is told the `Int`'s range.* The reader of request text refuses it before the field's rule is in reach, on both servers. Saying the field's range needs the rule at that reader, and on a built server that is a file this change does not edit.
- *An amount with a space after it is refused.* The reference says a `Decimal`'s JSON form is "its exact digits"; trimming would accept text that is not that. The sentence it is told today is "Write an amount such as 12.50."

**Tested.** `cargo test -p corvid-public-json --lib`: 107 passed, with `text_that_is_not_json_is_told_so_in_one_plain_sentence` new. `cargo test -p corvid-cli --test a_number_too_large_to_hold_is_refused_under_its_field_on_both_servers`: 5 passed, three of them new: the same bodies to `corvid serve` and to a built server, each answer compared whole and then held to the sentence, and `corvid act --json`. `--test a_refused_request_is_a_run_on_both_servers`: 5 passed. `cargo check --workspace --tests` finished with no error.

**Not tested.** The rest of the suite. A browser: no page reads `detail` of `invalid_json` (searched the page scripts and `scripts/` for it).

**How the new tests were seen to fail.** `text_that_is_not_json_for_another_reason_is_still_not_json` held the reader's words as the answer (`error.to_string()` equal to `serde_json`'s) and was changed with the code. The new tests hold the exact sentences; the answers before are the table above.
