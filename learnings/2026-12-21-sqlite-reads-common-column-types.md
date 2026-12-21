# A SQLite migration you wrote with `INT`, `BIGINT` or `VARCHAR` is read as you meant

Corvid writes SQLite columns as `INTEGER`, `TEXT` and `REAL`. A migration you wrote yourself with `INT`, `BIGINT`, `VARCHAR(80)` or `DOUBLE` used to be refused as a type Corvid does not create. Now Corvid reads those as SQLite itself does. A type naming `INT` holds integers. One naming `CHAR`, `CLOB` or `TEXT` holds text. One naming `REAL`, `FLOA` or `DOUB` holds reals.

What to know:

- **A key that is not exactly `INTEGER` needs `NOT NULL`.** In SQLite, such a key can hold NULL, so Corvid reports it as optional until the migration says `NOT NULL`.
- **Other types are still refused by name,** such as `NUMERIC`, `DATETIME` or `BOOL`. Corvid cannot tell what they hold.
