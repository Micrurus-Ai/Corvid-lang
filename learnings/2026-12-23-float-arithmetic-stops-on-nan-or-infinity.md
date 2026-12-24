# `Float` arithmetic stops on NaN or an infinity

A `Float` is always a finite number. An operation gives the IEEE-754 answer when that answer is a finite number, and otherwise stops the run, on `corvid run`, `corvid serve` and a built program alike, with a sentence naming the operation and its values:

- `1.0 / 0.0` and `0.0 / 0.0`: ``division by zero: `1.0 / 0.0` ``
- `5.5 % 0.0`: ``modulo by zero: `5.5 % 0.0` ``
- `1e308 * 10.0`: ``Float overflow: `1e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)``
- `(-1.0).pow(0.5)`, `0.0.pow(-1.0)` and `10.0.pow(400.0)`: a `pow()` sentence naming the call

Before 0.2.7 these were NaN or an infinity, which compared false with everything, showed on a page as `NaN` or `inf`, reached a prompt as `null`, and could not be written as JSON.

Negative numbers are not affected, and a result too small to tell from zero still rounds to `0.0`. Arithmetic written entirely as constants that always stops, and a division by a written `0.0`, are warned of while compiling (`W0215`); a constant call to a calc that reaches one is warned of the same way. A program that means "no value" writes `Option`:

```corvid
calc average(total: Float, count: Int) -> Option<Float>:
    if count == 0:
        return None
    return Some(total / count.to_float())
```

A local ONNX model that answers with a number that is not finite gives an unusable reply, which `try` can retry or catch.

The browser build (a preview) does not check yet: there, `Float` arithmetic still gives NaN and infinities.
