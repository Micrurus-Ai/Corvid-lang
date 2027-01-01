# An amount in a currency the request names

Round it to that currency's own places, then show it: `query.amount.round_half_even(query.currency.minor_digits()).format_currency(query.currency, "pl-PL")`. `corvid check` knows that this fits, in a route as in an agent, and warns (`W0501`) about an amount that is not rounded or is rounded to another currency.
