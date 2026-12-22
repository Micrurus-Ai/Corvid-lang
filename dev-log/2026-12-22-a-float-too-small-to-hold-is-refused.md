# A `Float` too small to hold is refused, not made zero

Readiness item 273, issue #1155, found while fixing 261.

**What was wrong.** A `Float` sent `1e-500` was read as `0.0` and taken, in a JSON body, a query, a form, a path, a flag of `corvid act` and `T.from_json(text)`, on both servers. The program held a number nobody sent, and a rule such as `between(0.000001, 1)` then refused a value the person never sent.

**Decided** (`docs/proposals/a-float-too-small-to-hold-is-refused.md`).

- **Refuse a nonzero number that reads as zero; take a subnormal.** Refusing subnormals too (`1e-320`) would keep every `Float` at full precision. But a program can compute a subnormal, and Corvid writes it as the shortest text that reads back as that float (`5e-324`). So refusing them would refuse a value Corvid itself wrote, from another Corvid program or from storage. A subnormal is a rounded nonzero number, which every `Float` is. Zero is a different number.
- **One reader.** `number_text::float(text)` says whether a `Float` holds the text, or whether the number is too large, too near zero, or not a number. It decides "too near zero" from the digits before the exponent, never from the float. The query, form, path and flag reader (`request_text_json`) and the decoder both call it. `Why::not_a_float` turns its answer into the reason. The old request-text grammar is kept as it was: Rust's float grammar, with no leading `+` and nothing without a digit (`inf`, `nan`).
- **The decoder asks only when it must.** Only a JSON number held as the float `0.0` is checked against its text as sent (`sent_json::number_as_sent`). A body with no zero `Float` costs nothing more. One with `0.0` reads its text once, which a refusal already does. A `Value` not read from text (a model's answer) has no text, and is taken as held.
- **Words.** "Write 0, or a number no nearer to zero than 5e-324." `5e-324` is the smallest number above zero a `Float` holds, written as a person types it; a unit test holds that it is taken. `found` is "the number 1e-500, too near zero to hold".
- **Strengthened while here.** Request text too large for a `Float` (`1e400`) was told "Write a number.", which is wrong advice to someone who wrote one. It is now told the range, as an `Int` is ("Write a number between -1.7976931348623157e308 and 1.7976931348623157e308."). The range is written from `f64::MIN` and `f64::MAX`.

**Tested.**

- Before the fix, the new `a_float_too_small_to_hold_is_refused_on_both_servers` failed. `POST /level {"level":1e-500}` got `200` with `0.0`, and `corvid act record --level 1e-500` exited `0`.
- After the fix it passes. It sends four refused numbers, ten taken ones and `1e400` five ways (a route's body, an action's JSON, an action's form, a query and a path) to both servers. It compares status, content type and body text, and holds the sentence, `value` as sent and `found`. Its second test drives `corvid act` by flag and by `--json`.
- Unit tests: `number_text` (3 new), `request_text` (1 new), `refusal_words` (1 new, and the two new sentences in the every-sentence check), `decode::tests::a_float_sent_a_number_that_reads_as_zero_is_refused_as_sent`, and `corvid-vm`'s `from_json_refuses_a_float_that_reads_as_zero`.
- After the fix: `corvid-public-json --lib`, 85 passed. `corvid-vm --lib public_json`, 21 passed. The new test, 2 passed. Tests that hold refusals: `a_refused_number_is_reported_as_sent_on_both_servers` (1), `serve_refusals_in_words` (3), `a_refusal_says_one_sentence_on_both_servers` (3), `act_command` (8) and `serve_actions` (25), all passed. `cargo check --workspace --tests` ran clean.
- The before-the-fix run used an earlier draft of the test. After it, I added the path route and the check of a body's `1e400` answer, and corrected three expectations of my own (below).

**Not tested.** The full workspace suite, and Windows and macOS; CI runs them. A model's typed answer is not covered by the change; it reads `1e-500` as `0.0` as before.

**Filed.** 281: a JSON body's number too large for a `Float` (or an `Int`) is refused as unreadable JSON, with no field named. The new test holds today's answer to it.

**My own mistake, caught by the test.** The first version of the test expected `1e-320` back as `9.99988671826831e-321`. A float is written as the shortest text that reads back as it, which is `1e-320`. It also expected `1.5e308` back as written, where JSON writes `1.5e+308`. And a "near zero" number in the test had too few zeros, so it was a subnormal. All three were the test's errors, not the code's. The two servers agreed on each.
