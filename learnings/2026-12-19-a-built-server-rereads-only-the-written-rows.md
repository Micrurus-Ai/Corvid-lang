# A built server re-reads only the rows a commit wrote

A `live` route in a program built with `corvid build --target=server` now works as it does under `corvid serve` after a commit. When the commit wrote a few rows of the table the page watches, the server reads only those rows and puts them in their places, instead of running the whole query again. Pages receive the same updates as before. The database does less work for each change, so a long live list stays cheap to keep current.

When the query's order cannot be matched exactly (text ordered under a Postgres locale, an optional column), or a commit writes more than 64 rows, the server reads the whole query, as `corvid serve` does.
