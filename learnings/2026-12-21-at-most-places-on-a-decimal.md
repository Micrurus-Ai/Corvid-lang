# How many places a `Decimal` may have

`at_most_places(n)` holds a `Decimal` to a number of digits after the point, alone or joined to a range with `and`, in either order:

```corvid
type NewInvoice:
    customer: String where len_between(1, 80)
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
    units: Decimal where at_most_places(0)
```

It goes on a record's field, a parameter and a table's column. Places are counted as written, because a `Decimal` keeps the digits it was written with and prints them: `12`, `12.5` and `1.50` are accepted by `at_most_places(2)`; `1.005` is refused, and so is `1.500`, which is the number `1.5` written with three places. `at_most_places(0)` accepts `7` and refuses `7.0`. `n` is a whole number from 0 to 28, the most places a `Decimal` holds.

A number in the source with too many places is a compile error. A value from a form, a query, a JSON body, an action's input or its own parameter, a model's answer or `from_json` is refused with one sentence: "Write an amount with at most 2 decimal places.", or, joined to a range, "Write a number between 0.01 and 100000 with at most 2 decimal places." The joined sentence is the same whichever of the two the value broke.

A value your code computes has the places its arithmetic gives it: `10.00 * 1.5` is `15.000`. Round it before it goes into the field, `(price * rate).round_half_even(2)`.

A form's field for the amount carries a `pattern` that takes no more digits after the point than the rule allows, so the browser stops `1.005` before it is sent. A published schema carries the same pattern, the number under `x-corvid-max-decimal-places`, and the rule in words in the description, so an assistant's call is held to it too.

This is the rule for an amount a page shows with `format_currency`, which never rounds and stops on an amount with more places than the currency has. With `at_most_places(2)` on the field, `1.005` is refused where it arrives and is never stored.

A length with `not_blank`, and a range with `at_most_places`, are the two pairs of rules that can be joined with `and`.

**Where it runs.** On the interpreter (`corvid run`, `corvid serve`, `corvid test`) and in a native build (`corvid build`, and a built server): the same program gives the same answer, and a value with too many places stops both with the same sentence, whether it was built in code, assigned to a field, passed to a ruled parameter, written to a table, read back from one, or read with `from_json`.

The compiler does not yet say where an amount with no bound on its places reaches `format_currency`; that is the next slice of [an amount the page cannot show](../docs/proposals/an-amount-the-page-cannot-show.md).
