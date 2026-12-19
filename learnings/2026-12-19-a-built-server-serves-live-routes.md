# A built server serves a live route

`corvid build --target=server` now builds a program with a `live` route that lets anyone watch (`requires anyone`). A signed-in page opens the live socket on the built server and gets the same frames as under `corvid serve`, byte for byte.

```corvid
server boards_app:
    live "/boards/{board}/cards" -> Card requires anyone:
        return Card.where(c -> c.board == path.board).order_by(c -> c.card)
```

What still runs under `corvid serve` only, refused at build by name:

- a `live` route that requires a signed-in caller;
- a program with both a `live` route and an action, because the socket offers its actions to the page.

The socket needs a signed-in session, as under `corvid serve`, so the program declares an `identity` block and the server needs `CORVID_SERVE_DATA_DIR`. A built server sees the commits its own routes make. On Postgres it also sees commits from other processes, and on SQLite it sees only its own, like `corvid serve`.
