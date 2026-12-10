# 2026-12-10: sign in through a built server

A program with an `identity` block now gets its sign-in routes in the server `corvid build --target=server` produces: `/auth/{provider}/login`, `/auth/{provider}/callback`, `/auth/logout` and `/auth/session`. They work as they do under `corvid serve`:

```sh
CORVID_SERVE_DATA_DIR=/var/lib/desk CORVID_CSRF_SECRET=... \
CORVID_OAUTH_GOOGLE_CLIENT_ID=... CORVID_OAUTH_GOOGLE_CLIENT_SECRET=... \
target/server/desk_server
```

The server refuses to start if a provider's client id or secret is missing, naming the variable. Sessions live in the same store under `CORVID_SERVE_DATA_DIR`, so a person signed in through either server is signed in for both. The development sign-in page (`corvid serve --dev-sign-in`) is not part of a built server.
