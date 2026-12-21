# A built server can sign people in for development

A server built with `corvid build --target=server` takes `--dev-sign-in`, as `corvid serve` does:

```sh
./target/server/main_server --dev-sign-in
```

It serves the same page at `/auth/dev`, where you sign in as any name with any of the roles the `identity` block declares. So a built program's signed-in routes, actions and approvals can be tried on your own computer without registering an application with a provider. The same rules hold: only the flag turns it on, the server refuses to start with it unless it listens on this computer, and the people it signs in are kept apart from real ones.

A built server now refuses an argument it does not take, naming it, where it used to ignore it: everything else a built server is told is set in its environment. A start command that passed a stray argument stops with that sentence and exit 2.

The page now says it is served "only by a server started with `--dev-sign-in`", on both servers.
