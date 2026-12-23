# The compiler says where an amount cannot be shown

`amount.format_currency(currency, locale)` never rounds: an amount with more digits after the point than the currency shows stops the program. The compiler now works out, for every `Decimal` that reaches it, how many digits after the point the amount can have, and says so before the program runs.

```corvid
type Invoice:
    customer: String
    amount: Decimal where at_most_places(2)

agent receipt(i: Invoice) -> String:
    return (i.amount * 1.0825).format_currency("USD", "en-US")
```

This is a compile error, `E0519`: "this amount always has at least 4 digits after the point and USD shows 2 digits, so `format_currency` would stop the program every time this runs: it never rounds". Its help line gives the fix, `.round_half_even(2)`.

What the compiler follows:

| The amount | Digits after the point |
| --- | --- |
| A number written in the source, `19.90` | as written: 2 |
| A field or parameter with `at_most_places(n)` | at most `n` |
| `x.round_half_even(n)` and the other rounding methods | exactly `n` |
| `a + b`, `a - b` | the larger of the two |
| `a * b` | the two added |
| A whole number | none |
| A local | what every value written to it can have; a running total of ruled amounts in a loop keeps their places |
| Anything else: a field with no rule, text parsed at run time, a loop's variable | not known |

Where the currency is written in the source:

- **Known to fit**: nothing is said.
- **Known never to fit**: the error above. The call would stop every time it ran.
- **Not known**: a warning, `W0501`, naming the amount and both fixes: round it where it is shown, or put `at_most_places(2)` on the field or parameter it comes from. A warning and not an error, because a program that stores only what it rounded is correct where the compiler cannot see it.

A currency chosen at run time has places the compiler cannot read. An amount fits it when it was rounded to that same currency's places, `amount.round_half_even(currency.minor_digits())`, or has no places at all; otherwise the warning is given. A currency written once in the source and read through a name, `euro: Currency = "EUR"`, counts as written.

**Where it runs.** This is the compiler's check, so `corvid check`, `corvid run`, `corvid serve`, `corvid test` and `corvid build` all give it. A program the error refuses is not taken by any of them; a program with the warning runs on the interpreter and as a built binary alike.

The expense tracker in `examples/` now puts `at_most_places(2)` on its amount, so `1.005` typed into its form is refused where it arrives and the page that lists expenses stays up.
