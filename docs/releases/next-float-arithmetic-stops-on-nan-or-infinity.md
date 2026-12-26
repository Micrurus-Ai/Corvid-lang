# Float arithmetic stops on NaN or an infinity

This page is the record the next release's notes copy under "What changed meaning". It is not a release's notes by itself.

## What changed

### `Float` arithmetic stops instead of making NaN or an infinity

`1.0 / 0.0` was an infinity, `0.0 / 0.0` and `5.5 % 0.0` were NaN, `1e308 * 10.0` and `10.0.pow(400.0)` were infinities, and `(-1.0).pow(0.5)` was NaN. Each now stops the run at its line, on `corvid run`, `corvid serve` and a built program alike, with a sentence naming the operation and its values:

| Before | Now the run stops with |
| --- | --- |
| `1.0 / 0.0` was an infinity, `0.0 / 0.0` NaN | ``division by zero: `1.0 / 0.0` `` |
| `5.5 % 0.0` was NaN | ``modulo by zero: `5.5 % 0.0` `` |
| `1e308 * 10.0` was an infinity | ``Float overflow: `1.0e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)`` |
| `(-1.0).pow(0.5)` was NaN | ``pow() of a negative number to a fractional power has no real answer: `(-1.0).pow(0.5)` `` |
| `0.0.pow(-1.0)` was an infinity | ``pow() of zero to a negative power is division by zero: `0.0.pow(-1.0)` `` |
| `10.0.pow(400.0)` was an infinity | ``pow() overflows: `10.0.pow(400.0)` does not fit in a Float`` |

The interpreter prints `error: arithmetic error: ` before the sentence, with the file, line and column; a built program prints `corvid: runtime error: ` before it and `, at line N` after it, as an overflowing `Int` does.

Every finite answer is exactly as before, bit for bit. Negative numbers are not affected: `-7.5 * 2.0` is `-15.0` and `-7.5 % 2.0` is `-1.5` as before; only an answer past the `Float` range on either side stops. A result too small to tell from zero still rounds to `0.0`.

Arithmetic written entirely as constants that always stops, such as `1.0 / 0.0`, and a division by a written `0.0`, are also a compile-time warning, `W0215`. A warning and not an error, so a program that compiled still compiles.

A local ONNX model that answers with a number that is not finite is an unusable reply, which `try` can retry or catch, where the NaN or infinity reached the program.

The reasons, and the alternatives that were not chosen, are in [the proposal](../proposals/float-arithmetic-stops-on-nan-or-infinity.md). The owner approved the change on 2026-12-23, for 0.2.7, to ship with the compile-time warning and without a warning-only release first: the compiler cannot see the values a program divides by while it runs.

### `%` on a `Float` in a built program gives the exact remainder

Fixed before the change above, on its own: a built program computed `%` on two `Float`s by dividing first, so `1e17 % 3.0` was `0.0` where the interpreter gave `1.0`, and `-0.0 % 1.0` lost its sign. Both now give the exact remainder.

## Who is affected

A program that divides by a `Float` that can be zero, multiplies past `1.7976931348623157e308`, or raises a negative number to a fractional power, and went on with the NaN or infinity: a value that compared false with everything, that a page showed as `NaN` or `inf`, that a prompt showed a model as `null`, and that an answer could not be written with.

## What to do

Where a divisor can be zero, check it first and say what the answer is then, for example `None` for "no value yet":

```corvid
calc average(total: Float, count: Int) -> Option<Float>:
    if count == 0:
        return None
    return Some(total / count.to_float())
```

Where the zero comes from an action's input, refuse it at the input with `where count > 0`, which tells the form, the backend call and an assistant alike.
