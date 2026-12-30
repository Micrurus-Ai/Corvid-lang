# A refused amount comes back as it was sent

An AI tester found on 30 December that a refusal made with `check` gives a `Decimal`'s `value` as a JSON number, or leaves it out (readiness 1165). The check shows an amount as the number it is in the program, `12.50`, and the answer read that text as JSON. `12.0` is a JSON number that reads back the same, `12.50` is not.

The answer already looks the refused field up in the request's own input for its label. The input's field now also says whether it holds a `Decimal`, and the answer then gives the amount as text. Both servers answer from this one place.
