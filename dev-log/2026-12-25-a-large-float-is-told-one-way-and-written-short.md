# A `Float` too large for an `Int` is told one way, and a large `Float` is written short

Market-readiness item 333, found writing the proposal for 317 (`docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`, follow-ups 6 and 7).

## What was wrong

- `to_int_truncated()`, `floor()`, `ceil()` and `round()` on a `Float` past the `Int` range stopped the interpreter with a type mismatch, `expected a Float within Int range for `floor`, got `1000…0.0``, carrying all 301 digits of `1e300`, and a built program with `expected a finite Float within Int range`. Two sentences, two kinds of error, for one failure.
- `to_string()` wrote `1e300` as 301 digits, because Rust's `Display` never uses an exponent. A value in a stop's sentence used a second writer (`float_text`, Rust's `{:?}`), which wrote `1e300` with no decimal point. `sqrt()` of a negative number wrote the value with `Display`, so `-4.0` read as `-4`. The REPL and `corvid test`'s messages wrote a whole `Float` as `2`. The differential verifier had its own copy of the `to_string` rule.

## What changed

- **One writer for a `Float`:** `corvid_ast::float_arith::float_text`. `corvid_runtime::number_text::float_to_string` (which the interpreter's `to_string()`, its printed result and a built program's `corvid_string_from_float` already called) now calls it; so do the arithmetic stop sentences, `sqrt`'s sentence, the REPL's `render_value`, and the differential verifier's source writer.
- **One stop for a `Float` that cannot become an `Int`:** `corvid_runtime::number_methods::float_to_int` and its sentence `FLOAT_TO_INT_FAILURE`, "a Float outside the Int range, or not a finite number, cannot become an Int". The interpreter's four conversions call `float_to_int` and stop with an arithmetic error; a built program's arithmetic failure kind 4 (`ffi_bridge/outage.rs`) says the same constant. Nothing in code generation changed.

## The rule for writing a `Float`, and why

The shortest digits that read back as the same number, always with a decimal point. From `0.0001` up to, not including, `1e16`, written out (`2.0`, `0.1`, `1000000000000000.0`); outside that, with an exponent and a point in the digits before it (`1.0e16`, `1.0e300`, `1.5e300`, `1.0e-5`, `2.5e-7`).

- **The thresholds are Python's `repr` and Rust's `{:?}`.** Past `1e16` a `Float` holds no more than 17 significant digits, so writing it out pads with zeros the number does not hold (`12345678901234567890.0` was written `12345678901234567000.0`, digits that look exact and are not). Below `0.0001` the leading zeros are hard to count.
- **The point stays in the exponent form** (`1.0e300`, not `1e300`), because Corvid's rule is that a `Float` always reads as one; `1e300` would read to a person as a whole number. Java writes `1.0E300` for the same reason.
- **Round trip:** `parse_float(x.to_string()) == x` for every finite value, held by a unit test over the edges and a both-engine test. The text is also a Corvid literal for the same number.
- **JSON keeps JSON's form** (`1e+300`), through `float_json`: a prompt's value, a trace and a JSON body are read by JSON readers, which do not need the point.

Alternatives considered:

1. **JavaScript's thresholds (`1e21`, `1e-7`).** Writes up to 21 digits, four of them zeros the number does not hold. Rejected for the reason above.
2. **Always the exponent form past some digit count, or `%g`-style.** `%.17g` writes `0.1` as `0.10000000000000001`; that is why native code moved off it. Rejected.
3. **`1e300` with no point, close to JSON's `1e+300`.** One fewer character, but a `Float` would then print like an `Int` written with an exponent, against the rule. Rejected.
4. **Keep two writers, one for sentences and one for `to_string()`.** A stop would then name `1e308` while printing the same value showed `1.0e308`. Rejected under "one implementation of each piece of logic".

## The sentence for a `Float` that cannot become an `Int`, and why

A built program stops through `corvid_runtime_fail(kind, line)` with no value and no method name. Naming both on both engines would need code generation to pass the value and the method to the runtime. So the sentence names neither, and says the two cases a reader needs (outside the range, or not a finite number). It is an arithmetic error on the interpreter (`arithmetic error: …`), as integer overflow is, and a runtime error in a built program (`corvid: runtime error: …, at line N`), as every arithmetic stop is. Naming the method and the value is filed below.

## What else writes a `Float`

- `print` and a printed result: `number_text::float_to_string`, so the new rule.
- A value interpolated into a prompt, a trace, a JSON body: `float_json`, JSON's form, unchanged.
- A stream's group key (`corvid-vm/src/interp/stream_ops.rs`, `group_key`) uses Rust's `to_string()` (`2` for `2.0`). Not changed: it is a key, not text a person reads; filed below.
- `otel_schema.rs` writes a span attribute with six decimals; that is the telemetry format, not changed.

## Found on the way

- `sqrt()` of a negative number named `-4.0` as `-4`; fixed here (the sentence now says `(-4.0)`).
- The REPL and `corvid test`'s failure messages wrote a whole `Float` as `2`; fixed here.
- Filed for the list: the conversion stop should name the method and the value on both engines (a built program would pass both to `corvid_runtime_fail`, in code generation).
- Filed for the list: a stream's group key on a `Float` field is Rust's `to_string()`; it should use `float_text` if the key is ever shown, and the native side should be checked to agree.

## Tested

- `cargo test -p corvid-ast --lib float_arith`: the writing rule, its thresholds and the round trip.
- `cargo test -p corvid-runtime --lib number_`: `float_to_int`, the sentence, `sqrt`'s sentence, and `to_string(1e300)` reading back through `parse_float`.
- **Not run here, run on CI:** `corvid-codegen-cl --test parity` `a_float_past_the_int_range_stops_every_conversion_with_one_sentence` (each of the four conversions, an arithmetic error with the same sentence on both engines), `a_large_or_small_float_is_written_short_and_reads_back_on_both_tiers`, `a_printed_float_keeps_its_point_and_a_large_one_is_short_on_both_tiers`, and the existing `float_stops` and `number_methods` tests with their sentences updated. Every native run in that suite refused to link locally (the shared target held a test-tools library built from another worktree, and the disk had no room for a separate target), so these were not seen to pass, or to fail before the change, on this machine.

Ran and passed locally: `corvid-ast --lib float_arith` (4), `corvid-runtime --lib number_` (11), `corvid-vm --lib` (345).
