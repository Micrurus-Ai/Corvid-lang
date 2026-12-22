# A constant that breaks a rule says the rule's own words

A value written in the source that breaks a field's or a parameter's rule is a compile error (E0402 for a field, E0406 for a parameter). When the rule has `else "..."`, the error now says those words, as a run that built the value would stop with them, and as the error for a constant call that builds it (E0269) already did:

```
type Order:
    count: Int where between(1, 9) else "Order 1 to 9"

agent main() -> Order:
    return Order(10)
```

```
[E0402] `Order.count`: Order 1 to 9 (this value is 10, which `between(1, 9)` refuses)
```

A rule without `else` words is told as before. E0269 also quotes a string literal in the call it names with its own spaces.
