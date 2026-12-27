# A very large or very small `Float` is written short, and a `Float` too large for an `Int` is told one way

This page is the record the next release's notes copy under its own heading, because what a correct program prints changed for a program that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

**A `Float` of `1e16` or more, or below `0.0001`, is written with an exponent**, keeping its decimal point. This is the text of `to_string()`, of a result `corvid run` prints, of a value in a stop's sentence, and of the REPL, on the interpreter and in a built program alike:

| Value | Before | Now |
| --- | --- | --- |
| `1e300` | `1000000000…0.0` (301 digits) | `1.0e300` |
| `-1e300` | `-1000000000…0.0` | `-1.0e300` |
| `1e16` | `10000000000000000.0` | `1.0e16` |
| `12345678901234567890.0` | `12345678901234567000.0` | `1.2345678901234567e19` |
| `0.00000025` | `0.00000025` | `2.5e-7` |
| `0.00001` | `0.00001` | `1.0e-5` |

Every value from `0.0001` up to, not including, `1e16` is written as before (`2.0`, `0.1`, `1500.25`, `1000000000000000.0`). The text is always the shortest that reads back as the same number, so `x.to_string().parse_float()` gives `x`, and it is a Corvid literal for the same number.

A value in a stop's sentence follows the same rule, so the overflow sentence now reads ``Float overflow: `1.0e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)``, and `sqrt` of a negative number names it as a `Float`: `sqrt() of a negative number (-4.0)`, where it said `(-4)`.

The REPL showed a whole `Float` without its point (`2`); it now shows `2.0`, as `to_string()` does.

JSON is unchanged: a value in a prompt, a trace or a JSON body is the JSON number (`1e+300`).

**A `Float` too large for an `Int` is told one way.** `to_int_truncated()`, `floor()`, `ceil()` and `round()` on a value past the `Int` range stop with an arithmetic error on both engines, naming the call and the value, then saying `a Float outside the Int range, or not a finite number, cannot become an Int`: for example `` `1.0e300.round()`: a Float outside the Int range, or not a finite number, cannot become an Int ``. The interpreter called it a type mismatch (`expected a Float within Int range for `floor`, got …` with every digit of the value), and a built program said `expected a finite Float within Int range`. Which values stop is unchanged.

## Who is affected

A program, tool or test that reads the text of a `Float` of `1e16` or more or below `0.0001`, for example to compare it with a fixed string, or that reads the words of the stops above.

## What to do

Compare numbers as numbers (`text.parse_float()`), or expect the new text. The values themselves, and which operations stop, are unchanged.
