# Text never reads as NaN or an infinity

Readiness item 243, #1223. Proposed, approved by the owner and built on 2026-12-23.

**What was wrong.** `text.parse_float()` read text as Rust reads a 64-bit float. So `nan`, `inf`, `-inf` and `Infinity` became NaN or an infinity, `1e400` became an infinity and `1e-500` became `0.0`. This happened on both engines alike. A NaN passes every comparison as false, so a check such as `kilos > 30.0` let it through, and the program found out only when it tried to write the answer as JSON. A query, a form, a path and a flag of `corvid act` already refused all of these, through `number_text::float`. A person's answer to `ask` for a `Float` had its own `raw.parse::<f64>()`, which was a second copy of the same reading.

**Decided** (`docs/proposals/text-never-reads-as-nan-or-infinity.md`).

- **One reading.** `parse_float` trims the text and reads it through `corvid_public_json::number_text::float`, the reading request text already used. I did not copy the check into `string.rs`, because two readings of what a `Float`'s text is would drift apart. `ask` for a `Float` now calls `parse_float`.
- **Words.** `nan` and the infinities get `not a number: `<text>``, the error `abc` already got. A program that matches the start of the error, or shows it to a person, keeps working. `1e400` and `1e-500` get "too large for a Float" and "too near zero for a Float", each followed by the sentence a server says for the same number (`Why::not_a_float(..).message()`), so there is one wording from one place.
- **A leading `+`.** The owner decided that both readings take one leading `+`. `parse_float` always read `+5`, while request text refused it with "Write a number.", which is wrong advice to a person who wrote one. `number_text::float` now strips one `+` and refuses a second sign (`++5`, `+-5`). A form or a query carries the sign as `%2B`, because a bare `+` there means a space.
- **Stability.** This is a change of meaning. The owner approved it in writing on 2026-12-23, to ship in 0.2.7 without a warning release, since no compiler warning can point at text a program reads while it runs. The release note is `docs/releases/next-text-never-reads-as-nan-or-infinity.md`.
- **Signature unchanged**: still `Result<Float, String>`. A typed error was considered and left out, because it would break every program that reads a number.

**Tested.**

- Before the change, each new or changed test was seen failing:
  - `number_text::tests::a_float_takes_one_leading_plus` and `request_text::tests::a_float_is_finite_and_a_bool_is_spelled_out` failed.
  - In `corvid-runtime --lib`, `string::tests::parse_float_never_reads_nan_or_an_infinity`, `string::tests::parse_float_tells_a_number_it_cannot_hold_what_to_write` and `human::tests::a_float_answer_is_read_as_parse_float_reads_text` failed. `parse_float_reads_every_finite_number_as_before` passed, as it should.
  - In the both-engine test `parity/reading_numbers.rs`, `parse_float_reads_the_same_numbers` and the new `parse_float_refuses_nan_infinities_and_numbers_it_cannot_hold` failed.
  - In `a_float_too_small_to_hold_is_refused_on_both_servers`, both tests failed: an action's form got `400` "Write a number." for `level=%2B5`, and `corvid act record --level +5` exited `1`.
- After the change, all of these passed:
  - `corvid-public-json --lib`: 93 passed.
  - The `string` and `human` tests in `corvid-runtime --lib`: 4 passed.
  - `cargo test -p corvid-codegen-cl --test parity reading_numbers`: 4 passed, interpreter and built binary compared.
  - `a_float_too_small_to_hold_is_refused_on_both_servers`: 2 passed. It sends `+5` to `corvid serve` and a built server, as a form, a query and a path, and through `corvid act`.
- `cargo check --workspace --tests` ran clean, with no warnings. `corvid verify --corpus tests/corpus` exited `1`, and the only divergences are in the deliberate `tests/corpus/should_fail/tier_disagree.cor`.

**Not tested.** The full workspace suite, and Windows and macOS; CI runs them. `ask` is tested at its reading function, not by typing into a running program. A browser's own `<input type="number">` does not accept a leading `+`, so a generated form never sends one; the change reaches what is typed into a query, a hand-written form or a flag.

**Found and filed.**

- 317, filed by the coordinator from this proposal: `Float` arithmetic makes NaN and infinities without a word (`0.0 / 0.0`, `1.0 / 0.0`).
- 319: an `Int` sent as text still refuses `+7`, which a `Float` beside it now takes, and `"+7".parse_int()` reads.
