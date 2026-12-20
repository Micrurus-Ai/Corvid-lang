# `+=` on a list's `Decimal` or time item builds natively

`corvid build` now builds a program that updates a list's `Decimal`, `Duration` or `Instant` item in place, as the interpreter runs it:

```corvid
agent main() -> String:
    prices: List<Decimal> = [1.50, 2.25]
    prices[0] += 0.75
    prices[1] *= 2
    return prices[0].to_string() + " " + prices[1].to_string()
```

It prints `2.25 4.50` on both. The index is read once. `+=` on a map's `Decimal` value is still refused by the checker, on both engines.
