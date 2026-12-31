# A limit of nothing is not shown to a reviewer

The approvals page names a request's cost limit only when its policy sets one above zero. In a `match`, an arm that does nothing gives `nothing`: `Err(_) -> nothing`. A bare `12.5` is a `Float`; write `amount: Decimal = 12.5` for money, which is what has `format_currency`.
