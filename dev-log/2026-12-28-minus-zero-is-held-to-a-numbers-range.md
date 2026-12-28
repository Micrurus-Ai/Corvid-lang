# `-0` is held to a number's range

Issue #1541. An AI tester of 2026-12-28 sent `{"n":-0}` to a route whose body is `Pick { n: Int where between(1, 30) }` and was answered `200` with `0`, on `corvid serve` and on a built server (nightly-2026-12-28-9d7c412). The handler ran with a value its rule refuses.

**Reproduced.** With the tester's own `corvid` (0.2.7-beta.2, 9d7c412), copied, before any change, on `corvid serve`:

| Sent | To | Answer |
| --- | --- | --- |
| `{"n":-0}` | `POST /pick` (a route's body) | `200`, `0` |
| `{"n":-0}` | `POST /actions/echo_pick` (an action that takes the record) | `200`, `0` |
| `{"n":-0}` | a route whose body has `n: Option<Int> where between(1, 30)` | `200`, `0` |
| `{"n":-0}` | `POST /actions/echo_param` (`n: Int where between(1, 30)`) | `500 handler_failed`; the log: "this value is 0, which `between(1, 30)` refuses, in this call to `echo_param`" |
| `{"n":0}` | each of the four | `400`, `Write a number between 1 and 30.` |
| `n=-0` | a query, a form | `400`, `Write a number between 1 and 30.`, `found` `-0` |

**The cause.** One number was read two ways. serde_json reads `-0` as the float `-0.0`, since a 64-bit integer has no minus zero. The decoder's `Int` arm asked the `Value` for an integer, got none, and read the number's text as it was sent, where `-0` is the whole number 0 written plainly: it built 0. The rule's check (`rule_refuses`) then measured the same number, asked the `Value` for an integer, got none, and took that to mean there was nothing to measure. So the decoder said "0" and the rule said nothing. `-0` is the only JSON number the two readings disagreed on: every other number a `Value` holds as a float is refused by the text reading (a point, an exponent, a fraction, out of range) before a rule is asked. A query and a form were right because their text is read once, into an integer, before the rule sees it.

The `500` was the same hole: the action's parameter passed the decoder's rule check, and the interpreter's own check of the call caught it as a failure of the program.

**What changed.** `decode.rs`: `int_of` is the one reading of a whole number from a JSON number. The decoder builds the value from it and `rule_refuses` measures what it returns, so a rule is held on the number the handler is given. Where `rule_refuses` is handed a number that is no `Int` (it is not, on any path today: the type refuses it first), it answers with the type's own refusal and never passes the value unmeasured. A refusal by the rule names the number as it was sent (`-0`, where the `Value` would write `-0.0`).

**Decisions.**

- *`-0` is the whole number 0.* It was already so: the decoder took `-0` for an `Int` with a test that says "`-0` is a whole number written plainly, which an `Int` takes", and a query's and a form's `-0` are 0. Refusing `-0` as no whole number would make the JSON body the odd one out and refuse `between(0, 30)` a zero it holds. A whole number written with a point or an exponent (`3.0`, `1e0`, `-0.0`) stays refused as before, told to write it plainly.
- *One reading, not a second check.* The other fix was to leave two readings and add `-0` to the rule's. That keeps the weakness: the next number the two disagree on is passed again. With one function the rule cannot measure another number than the decoder built.
- *A number the rule cannot read is refused, not passed.* `None` there meant "the rule admits it" and "there was nothing to measure" at once. The second is now a refusal.

**Every number shape, before and after.** For `Int where between(1, 30)`; "JSON" is a route's body, an action's whole input, an optional field and an action's own parameter, which now answer alike.

| Sent | JSON, before | JSON, now | Query and form (unchanged) |
| --- | --- | --- | --- |
| `-0` | `200` with `0`; `500` as an action's own parameter | `400`, the range's sentence, `found` `-0` | `400`, the range's sentence |
| `0`, `31` | `400`, the range's sentence | the same | the same |
| `1`, `5`, `30` | `200` with the number | the same | the same |
| `-0.0`, `0.0`, `30.0`, `31.0` | `400`, `Write a whole number, with no decimal point.` | the same | the same |
| `1e0`, `1E+0`, `-0e0`, `2.5` | `400`, `Write a whole number.` | the same | the same |
| a 23-digit integer, `1.0e400` | `400`, `Write a whole number between -9223372036854775808 and 9223372036854775807.` | the same | the same |

For `Decimal where between(1, 30)`, sent as its text (JSON, a query and a form alike), nothing changed: `-0`, `0`, `-0.0`, `0.0`, `31`, `31.0`, `30.000000000000000000001` and a 23-digit number are refused by the range; `30.0` and `5` are taken; `1e0` and `1.0e400` are told `Write an amount such as 12.50.` A JSON number where the text is wanted is told `Write an amount as text, such as "12.50".` A `Float` takes no rule: `between` on a `Float` field is a compile error (`E0404`), so there is no range for a float's `-0.0` to get past.

**Found and fixed on the way.** A number sent where a `Decimal`'s text is wanted was named as the `Value` held it, not as it was sent: `the number -0.0` for `-0`, `the number 1.2345678901234568e+22` for a 23-digit number, `the number 0.0` for `1.0e400`. `needs_a_string` now names it as it was sent, through the helper the rule's refusal uses (`sent_json::number_as_written`). Its own commit.

**Found and not fixed.** JSON that is handed over already read, and not as a request's text, has no text as sent (by the code, a model's reply, a tool's result and an assistant's `tools/call` arguments; none was run), so `-0` for an `Int` there is the float `-0.0` and is refused as "a whole number written with a decimal point". It is refused, so no rule is skipped, but the reason is wrong for a sender that wrote `-0`. Reported to the owner as a new item.

**How the new tests were seen to fail.** On the decoder as it was: `cargo test -p corvid-public-json --lib` gave `108 passed; 3 failed`, the three being `minus_zero_is_held_to_a_fields_range`, `every_number_shape_is_held_to_an_ints_range` ("`-0` as a field: left: None, right: Some("Write a number between 1 and 30.")") and `a_number_an_int_does_not_read_is_never_passed_by_its_rule` ("-0.0 was passed unmeasured"). With the old decoder put back, `cargo test -p corvid-cli --test minus_zero_is_held_to_a_numbers_range_on_both_servers` failed `minus_zero_is_refused_as_zero_is_on_both_servers` and `every_number_shape_is_held_to_an_ints_range_on_both_servers`, both servers answering `200`. The `Decimal` range tests passed before and after: they hold what was already right. The wording of a number sent for a `Decimal` was not run failing as a test; the old words are the ones recorded above from the tester's `corvid`.

**Tested.** `cargo test -p corvid-public-json --lib`: 111 passed. `cargo test -p corvid-cli --test minus_zero_is_held_to_a_numbers_range_on_both_servers`: 4 passed; it sends 16 ways of writing a number to a route's body, an action's whole input, an action's own parameter, an optional field, a query and a form, and 13 texts to a `Decimal`, to `corvid serve` and to a built server, and compares the two answers whole. The same 156 requests sent by hand to a `corvid serve` of the fixed build differ from the tester's build only in the rows above. `cargo check --workspace --tests` finished with no error.

**Not tested.** The rest of the suite, which CI runs whole on this pull request. `T.from_json(text)` with `-0`, which reads through the same decoder, was not run on its own. A model's reply, a tool's result and an assistant's `tools/call` with `-0`: read in the code only.
