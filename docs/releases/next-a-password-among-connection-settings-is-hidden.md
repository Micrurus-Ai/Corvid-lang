# A password among connection settings is hidden

## Fixed

- **A PostgreSQL password written as `host=db user=app password=...` is replaced in logs, traces and error messages,** as one in a `postgres://` address was. **What to do:** if a program of yours reads its database's address in that form, look for the password in logs and traces you kept or shared, and change it if you find it.
