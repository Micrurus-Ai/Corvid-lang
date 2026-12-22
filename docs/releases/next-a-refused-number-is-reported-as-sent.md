# A refused number is reported as it was sent

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A number refused for an `Int` in a JSON body, an action's input or `T.from_json(text)` is now reported as it was sent, on `corvid serve`, a built server and `corvid act --json`. Before, the number was read into a 64-bit float before the refusal described it, so the refusal named another number:

```corvid
type Order:
    quantity: Int
```

| Sent as `quantity` | `found` before | `found` now | `value` before | `value` now |
| --- | --- | --- | --- | --- |
| `1e-500` | `0.0, a whole number written with a decimal point` | `the fractional number 1e-500` | `0.0` | `1e-500` |
| `1.00000000000000001` | `1.0, a whole number written with a decimal point` | `the fractional number 1.00000000000000001` | `1.0` | `1.00000000000000001` |
| `18446744073709551617` | `the out-of-range integer 1.8446744073709552e19` | `the out-of-range integer 18446744073709551617` | `1.8446744073709552e19` | `18446744073709551617` |
| `1e2` | `100.0, a whole number written with a decimal point` | `1e2, a whole number written with an exponent` | `100.0` | `1e2` |
| `2.000` | `2.0, a whole number written with a decimal point` | `2.000, a whole number written with a decimal point` | `2.0` | `2.000` |
| `9007199254740993.0` | `the out-of-range integer 9007199254740992.0` | `9007199254740993.0, a whole number written with a decimal point` | `9007199254740992.0` | `9007199254740993.0` |

The entry's `message` follows: a fraction such as `1.00000000000000001` is told "Write a whole number." where it was told to drop a decimal point it needs, and `1e2` is told "Write a whole number.". `-0`, a whole number written plainly, is now taken as `0`. The status, `400`, and which values are refused are unchanged, as are numbers a 64-bit float writes as they were sent (`2.0`, `1.5`, `9223372036854775808`).

The same reading of a number's text decides what request text is told, so a query's or a form's `99999999999999999999.0` is told the range ("Write a whole number between ...") where it was told to drop the decimal point.

## Who is affected

A program or a test that reads `found`, `message` or `value` of a refused number and expects the float the number was read into.

## What to do

Nothing, unless a test holds the old words or the old `value` for one of these numbers; change it to the number as sent.
