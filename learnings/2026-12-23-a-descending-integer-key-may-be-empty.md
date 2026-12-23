# A descending integer key may be empty

On SQLite, a table's only `INTEGER PRIMARY KEY` column can never be empty, and Corvid reads it as never empty. One spelling is different: `id INTEGER PRIMARY KEY DESC`, written on the column, can hold an empty value. Corvid now reads that form as it is stored.

If a table made by another tool has such a key without `NOT NULL`, declare the column `Option<Int>`, or add `NOT NULL` to the table. Otherwise `corvid migrate status` and the server's start check say the column is not stored as declared.

`PRIMARY KEY (id DESC)`, written at the end of the table, is still never empty.
