# 2026-12-09: try an app with sign-in on your own computer

A program with an `identity` block could not be served until you had registered an application with Google (or another provider) and set its client id and secret. Now:

```sh
corvid serve main.cor --dev-sign-in
```

Open `/auth/dev`. The page lists the roles your `identity` block declares. Type a name, tick roles, and you are signed in with an ordinary session: actions, `requires`, approvals and assistants behave as they will with a real provider.

- Your app's own sign-in link (`/auth/google/login`) leads to the page.
- Sign in under a second name to be a second person. An approval needs one: the reviewer may not be the person who asked.
- Signing the same name in again with other roles replaces the roles it had.
- Nothing changes in your source. The `identity` block stays the production one.

It cannot be used for a real deployment:

- only the flag turns it on;
- the server refuses to start with it unless it listens on `127.0.0.1` or `[::1]`;
- users and sessions made on the page are kept in memory and gone when the server stops, even with `CORVID_SERVE_DATA_DIR` set.

Without the flag nothing changed: the server still refuses to start until the provider's credentials are set, and the message now mentions the flag.

Limits today: invitations and `corvid auth grant` are not seen while the flag is on; Safari does not keep the session cookie on `http://localhost`.
