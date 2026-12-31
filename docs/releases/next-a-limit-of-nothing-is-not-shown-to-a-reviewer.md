# A limit of nothing is not shown to a reviewer

## Fixed

- **The approvals page no longer says "cost limit: $0.0"** of a request whose policy declares `max_cost_usd: $0.0`. Beside a refund it read as though nothing were paid. Any other limit is shown with its cents, "$5.00".
- **`Err(_) -> pass` in a `match` is told to write `nothing`.** The message said that `pass` cannot be a name.
- **A method of money called on a bare number says so.** `12.5.format_currency(...)` is told that `12.5` is a `Float` and money is a `Decimal`, with the line to write.
