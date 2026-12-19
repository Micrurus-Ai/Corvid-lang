# A built server can be told to keep nothing

A server built with `corvid build --target=server` that signs people in still asks you where it keeps sign-ins, approvals and held requests. It is the server you deploy, so it never chooses for you. There are now two answers:

- `CORVID_SERVE_DATA_DIR=/var/app/state` keeps them across restarts, as before.
- `CORVID_SERVE_STATE=memory` keeps them only while the server runs, like `corvid serve` with no directory. The server says so when it starts, in the same words as `corvid serve`.

```
CORVID_SERVE_STATE=memory ./target/server/main_server
```

With neither set, or both, it refuses to start and names both.

Two smaller changes come with it:

- A built server with a data directory no longer needs `CORVID_CSRF_SECRET`. Without it, the server keeps a secret in the data directory, as `corvid serve` does. Set it when several copies of the server must agree.
- A built server told to keep nothing stops gracefully on Ctrl-C or SIGTERM, finishing requests in flight for up to ten seconds, and removes its directory.
