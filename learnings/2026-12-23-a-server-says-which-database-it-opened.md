# A server says which database file it opened, and makes none

A relative SQLite `location`, such as `location: "desk.sqlite"`, is read from the directory a program is started in, as it always was. When `corvid serve` or a built server refuses to start because tables are missing, the refusal now ends with a line naming the file:

```text
database `desk` has no file at `/srv/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/srv`; start from the directory that holds the database, or make it from the project's directory with `corvid migrate up --database /srv/desk.sqlite`
```

When the file is there and only lacks tables, the line says which file was opened instead:

```text
database `desk` is the file `/srv/app/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/srv/app`
```

A table no longer makes its database's file. Before, a server started in the wrong directory left an empty `desk.sqlite` there. Only `corvid migrate up` makes the file now. `std.db`'s `db_open` still makes the file it is asked to open, and PostgreSQL is unchanged.
