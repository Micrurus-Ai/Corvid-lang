# A role that only reads can start a server

A server that only shows data can use a PostgreSQL role with `USAGE` on the schema and `SELECT` on its tables. The check at the start, that each table is as declared, reads the tables' keys as that role too. Run `corvid migrate up` with a role that may change the tables.
