### A test has a database of its own

A test never opens the application's database. Each test finds the tables the program declares, with no rows; what it adds is gone when it ends. A numbered key starts at 1 in every test, and tests do not see each other's rows.

```corvid-fragment
test lending_adds_a_loan:
    assert lend("Tent") == 1
```

It needs no migration: the tables are made from the declarations.

Not yet: a table in a Postgres database. A test that reaches one is refused and says so.
