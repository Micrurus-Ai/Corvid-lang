# An index you wrote yourself counts, whatever you named it

Corvid works out the indexes a table needs from the program's queries and `unique` lines. It used to look for each one by the name it gives it, such as `extraction_jobs_by_owner_id`. An index you wrote yourself on the same columns, under your own name, did not count. `corvid migrate plan` added a second copy, and a server refused to start.

Now an index counts by what it does:

- **For a query,** any index whose columns begin with the ones the query needs. An index on `(owner, id, spent)` serves a query on `owner` and `id`.
- **For a `unique` line,** a unique index on exactly those columns. A unique index on more columns would let two rows share these.
- **An index with a `WHERE`,** or one on an expression, does not count, because it answers only some queries.
- **A `searched approximately` column's index** still counts only under Corvid's name, for now.

Corvid never drops an index you wrote, even when its own does the same job.
