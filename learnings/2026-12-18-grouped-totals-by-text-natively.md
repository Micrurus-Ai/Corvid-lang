# Grouped totals by text run in a built program

`count_by`, `sum_by` and `by_key` over a text column now run in a
program built with `corvid build`, with the same answer as `corvid run`,
keys in the order the database gives them. Grouping by an `Int` or
`Bool` column still runs only on the interpreter. A built program
refuses it at build, by name.
