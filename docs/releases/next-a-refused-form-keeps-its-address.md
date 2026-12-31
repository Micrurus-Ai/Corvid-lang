# A refused form keeps its address

## Fixed

- **A refused form comes back with the query it was posted with.** For a route that reads a query and a form, the query was lost when the form was corrected and sent again: the request was refused, or answered as though an optional query had never been there.
- **A built server no longer draws the form again when the query is what was refused.** It says what is wrong with the query, as `corvid serve` does.
