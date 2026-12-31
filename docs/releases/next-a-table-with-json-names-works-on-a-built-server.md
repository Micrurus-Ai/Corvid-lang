# A table whose fields have JSON names works on a built server

## Fixed

- **A built server can write and read a table with a field that has a JSON name of its own,** `@json(key: "text")`. Adding a row answered `500`, though the same program ran under `corvid serve`.
- **Under `corvid serve`, a delete on such a table can be undone.** It answered `500 undo_failed`.
