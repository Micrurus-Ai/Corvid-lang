# 2026-12-10: a built server runs signed-in routes

Routes that `requires` a signed-in caller now run in the server `corvid build --target=server` produces, checked exactly as `corvid serve` checks them:

```corvid
server desk:
    route POST "/cards" body Card -> json String requires permission("board.edit"):
        return "added " + body.title + " by " + actor.id
```

```sh
CORVID_SERVE_DATA_DIR=/var/lib/desk CORVID_CSRF_SECRET=... target/server/desk_server
```

The server reads sessions from the same store `corvid serve` keeps in `CORVID_SERVE_DATA_DIR`. It refuses to start if that variable or `CORVID_CSRF_SECRET` is missing. No session is `401`; too little authority, or a state-changing request without its `X-CSRF-Token`, is `403`. The handler's `actor` is the verified caller.

Signing in through the built server, actions and `@approval` come next. Until then, a session must be created by `corvid serve` against the same store.
