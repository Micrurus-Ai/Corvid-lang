# `-0` is held to a number's range

`-0` in a JSON body is the whole number 0, and a range on an `Int` now holds on it. With `n: Int where between(1, 30)`, `{"n": -0}` is answered `400` with the entry `{"n": 0}` gets, `Write a number between 1 and 30.`, and `found` names the number as it was sent, `-0`. Before, the handler ran with 0, and a rule on an action's own parameter answered `500`.

It is the same for a route's body, an action's input, an optional field and an action's own parameter, on `corvid serve` and on a built server. A query and a form already refused it.

A number sent where a `Decimal`'s text is wanted is now named as it was sent too: `the number -0`, where the refusal said `-0.0`, and a 23-digit number is shown whole, where it was shown as `1.2345678901234568e+22`.
