# The start check finds a key for a role that only reads

The check a server makes at its start, that each PostgreSQL table is as declared, finds a table's key also as a role with only `USAGE` on the schema and `SELECT` on its tables. Before, it said the key was not the stored one, and the server did not start. Run `corvid migrate up` with a role that may change the tables.
