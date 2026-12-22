# A refused number is reported as it was sent

A number sent for an `Int` and refused is told as it was written, in the entry's `found` and `value`, on `corvid serve`, a built server, `corvid act --json` and `T.from_json(text)`:

```corvid
type Order:
    quantity: Int
```

Sending `{"quantity": 1.00000000000000001}` is answered `400` with

```json
{"found":"the fractional number 1.00000000000000001", "message":"Write a whole number.", "value":1.00000000000000001, ...}
```

`1e-500` is a fraction, not `0.0`; `18446744073709551617` is "the out-of-range integer 18446744073709551617", shown whole; `1e2` is "1e2, a whole number written with an exponent"; `2.000` is "2.000, a whole number written with a decimal point". Before, each was read into a 64-bit float first and the refusal named that float.

`-0` is a whole number written plainly, and an `Int` takes it as `0`.
