# `+=` on a `Decimal` or time field builds natively

A record's field that holds a `Decimal`, an `Instant` or a `Duration` can be updated in place with `+=`, `-=` and `*=` in a built program, as on the interpreter:

```corvid
type Bill:
    amount: Decimal where between(0.01, 100000)

agent total(prices: List<Decimal>) -> Decimal:
    bill = Bill(0.01)
    for price in prices:
        bill.amount += price
    return bill.amount
```

It means `bill.amount = bill.amount + price`, so a rule on the field is checked on the new value, and a sum past the range stops the run with the same sentence on both. `corvid build` used to refuse this program; it builds it now.
