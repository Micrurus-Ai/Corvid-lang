# A whole number takes a leading plus

Readiness item 319, found while building 243 (#1223).

**What was wrong.** After #1223, a `Float` sent as text (a query, a form, a path, a flag of `corvid act`) took one leading `+`. An `Int` beside it still refused `+7` with "Write a whole number.", which is wrong advice to a person who wrote one. `"+7".parse_int()` already read `7`.

**Decided.** The owner decided on 2026-12-23 that an `Int` takes one leading `+`, under the same rule as a `Float`, to ship in 0.2.7. It only accepts text that was refused before, so it is not a change of meaning; the release note says so.

- **One step.** `number_text::without_a_leading_plus` takes off one `+`, and refuses a second sign (`++7`, `+-7`). `number_text::float`, `number_text::read` (the exact reading of a whole number's text) and the `Int` arm of `request_text_json` each call it. I did not write a second copy of the `+` check.
- **Why `read` takes it too.** `read` decides what a refused number is told. With the sign taken, `+7.0` is told "Write a whole number, with no decimal point." as `7.0` is. `read` also reads a JSON body's number text, and JSON never has a leading `+`, so a JSON body is unchanged.

**Tested.**

- Before the change these failed:
  - `number_text::tests::a_whole_number_takes_one_leading_plus` and `request_text::tests::an_int_is_digits_with_an_optional_sign`.
  - Both tests in `a_float_too_small_to_hold_is_refused_on_both_servers`. An action's form got `400` "Write a whole number." for `n=%2B7`, and `corvid act tally --n +7` exited `1`.
- After the change, these pass:
  - `corvid-public-json --lib`. This includes `refusal_words`' whole-number test, which now holds `++7` as not a number and `+7.0` as a whole number with a point.
  - The two-server test. It sends `+7` to an `Int` as a form, a query and a path to `corvid serve` and a built server, and through `corvid act`, and checks that `++7` is still refused.
  - `corvid-public-json --lib`: 94 passed.
  - The two-server test: 2 passed.
  - `cargo check --workspace --tests` ran clean.

**Not tested.** The full workspace suite, and Windows and macOS; CI runs them. A browser's own `<input type="number">` does not accept a leading `+`, so a generated form never sends one.
