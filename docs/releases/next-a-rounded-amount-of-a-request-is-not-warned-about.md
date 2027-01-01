# A rounded amount of a request is not warned about

## Fixed

- **`W0501` no longer warns about an amount a route rounds as the warning says to:** `query.amount.round_half_even(query.currency.minor_digits()).format_currency(query.currency, "pl-PL")`. The same line in an agent was not warned about; in a route, with the currency read from the request, it was.
