# A public page knows who is signed in

2026-12-17

A route that says `requires anyone` lets everyone in, and now also knows who is signed in, if anyone. `actor` is `Some(person)` when someone is signed in and `None` when nobody is:

```corvid
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

traces: none

server site:
    route GET "/" -> html requires anyone:
        return match actor:
            Some(person) -> "Signed in as " + person.id
            None -> "Sign in"
```

- A request that changes something and carries a session must carry the CSRF token, or it is refused.
- A route with no `requires` line still has no `actor`; the error says to write `requires authenticated` or `requires anyone`.
- `corvid serve` runs it today. A server built with `corvid build --target=server` refuses such a route by name until it can pass the person too.
