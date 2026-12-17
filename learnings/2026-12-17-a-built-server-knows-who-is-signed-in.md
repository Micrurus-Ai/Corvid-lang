# A built server knows who is signed in on a public page

A server built with `corvid build --target=server` now runs a route that says `requires anyone` and reads `actor`, as `corvid serve` does: `actor` is `None` when nobody is signed in and `Some(person)` when someone is, and a request that changes something and carries a session without its CSRF token is refused with `403`.

```corvid
server front:
    route GET "/" -> json String requires anyone:
        return match actor:
            Some(person) -> "signed in as " + person.id
            None -> "nobody"
```

Also fixed: a built server used to answer `401` to a signed-out visitor on any `requires anyone` route, and would not start without `CORVID_SERVE_DATA_DIR` and `CORVID_CSRF_SECRET` even when the program signs nobody in. Now an open route lets everyone in, and a program with no `identity` block starts without either setting, as under `corvid serve`.
