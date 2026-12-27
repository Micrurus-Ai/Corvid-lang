# A built program opens its own database

`corvid build` now builds a program that opens a SQLite file with `std:db` and writes to it. The built program gives the same answers as `corvid run`.

```corvid
import "std:db" use db_open, db_execute, db_query, db_param_text

agent count_orders(customer: String) -> String:
    return match db_open("orders.sqlite"):
        Ok(handle) -> match db_query(handle, "select id from orders where customer = ?1", [db_param_text(customer)]):
            Ok(rows) -> rows.length().to_string() + " orders"
            Err(why) -> "could not read: " + why
        Err(why) -> "could not open: " + why
```

```toml
# corvid.toml
[io]
root = "data"
```

The database file must be under the same `[io] root` as a program's files. With no root, opening a file is an `Err` that names `[io] root`. `":memory:"` needs no root. Every parameter is bound as data, so text that looks like SQL is stored as text.

What a built program cannot do yet:

- **Read the values in its rows.** `db_query` answers one `DbResult` per row, with counts, not column values. Reading values takes `db_query_rows`, which `corvid build` still refuses by name; keep such a program on `corvid run`. A declared `table` reads and writes its rows in a built program today.
- **Replay a run that wrote to its database.** Replay refuses the write and stops the run as a divergence, alike on both engines.
