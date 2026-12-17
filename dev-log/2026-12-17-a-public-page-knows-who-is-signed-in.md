# A public page knows who is signed in

2026-12-17. Market readiness item 160, its second half; [proposal](../docs/proposals/a-public-page-knows-who-is-signed-in.md), slice 1.

## What was done

In a route that says `requires anyone`, `actor` is an `Option<Actor>`: `Some(person)` with a valid session, `None` without one. One public page can now show "Signed in as …" or a sign-in link.

- **The shared step.** `corvid_runtime::route_policy::optional_session` returns `None` when there is no session, or one that no longer resolves. It returns the person, with their roles and permissions, when there is one. A state-changing request that carries a session but no CSRF token is refused `403`, so a page on another site cannot act as the person through an open route. A built server will call the same step.
- **`corvid serve`** runs that step for a `requires anyone` route and passes `actor` as `Some` or `None`.
- **The resolver** binds `actor` in a `requires anyone` route, and the **checker** types it `Option<Actor>`. A route that never reads `actor` takes no `actor` parameter, so its handler is as it was on both servers.
- **E0342**, for `actor` in a route with no `requires` line, now names both ways: `requires authenticated` for a private page, `requires anyone` for a public page that wants to know who is there. The error reference is regenerated.
- The authentication guide and the book describe it, and say where it runs.

## Narrowed

A built server refuses such a route by name. Today native code refuses the `match` on an `Option<Caller>`; a refusal in `route_main.rs` catches any other use of the optional `actor`. The macOS session builds the native half (slice 2) and lifts the refusal, with a test that runs both servers. That is agreed with it.

## Found

Binding `actor` in every `requires anyone` route would have given an unused parameter to routes that built natively before, and they would have been refused. A test now builds such a route as a native server.

## Tested

- `a_public_page_knows_who_is_signed_in.rs` (new, 5 tests):
  - signed out, signed in, and with a stale session;
  - a `POST` with the token, with the cookie alone (refused `403`), and with no session;
  - the checker refusing `actor` used as a person, and E0342 naming both ways;
  - a built server refusing by name;
  - a public route that never reads `actor` still building natively (138 seconds).
- `corvid-resolve` and `corvid-codegen-cl` unit tests (111), `serve_actions`, the docs drift gate, the book's snippets and the error reference passed. `cargo check --workspace` is clean.
- Not tested: a real browser with a real provider. The tests use seeded sessions.
