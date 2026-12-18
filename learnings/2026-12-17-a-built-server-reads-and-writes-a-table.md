# A built server reads and writes a table

A server built with `corvid build --target=server` now runs table operations in its routes, as `corvid serve` does:

```corvid
server desk_api:
    route POST "/tickets" body NewTicket -> json String:
        kept = Ticket.add(body.subject)
        return "ticket " + kept.id.to_string() + ": " + kept.subject

    route GET "/tickets/{id: Int}" -> json String:
        return match Ticket.get(path.id):
            Some(ticket) -> ticket.subject
            None -> "no ticket " + path.id.to_string()
```

- `get`, `insert`, `add`, `save` and `delete` give the same answers from the built server as from `corvid serve`.
- **Before it listens**, the built server checks that every table the program declares is in its database as declared. A missing table, or a column added in the source and not migrated, stops it with `corvid serve`'s sentence and its own name:

  ```text
  `desk_server` did not start: table `Ticket` of database `desk` has no column `note` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
  ```

  A database that cannot be reached is a warning, as under `corvid serve`.
- Still refused by name in a built server, as in a built program: queries (`where`, `all`), aggregates and `atomic:`.
