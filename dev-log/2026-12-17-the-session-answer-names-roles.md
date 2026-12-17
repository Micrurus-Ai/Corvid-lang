# The session answer names the person's roles

2026-12-17. Market readiness item 156, its third point.

## What was done

`GET /auth/session` answered the signed-in person's id, organisation and name, but not their roles. So a page could not show or hide what the person may do without asking an action and being refused. The answer now also carries `roles`, read fresh from the store, and `permissions`, what those roles grant. The permissions come from `auth::effective_permissions_for`, the same function a route's `requires permission(...)` is decided by.

Both servers answer `/auth/session` from `corvid_runtime::sign_in::answers::session`, so a built server answers the same. The JSON is an addition; nothing in it moved.

## Tested

- `native_routes::a_built_server_answers_sign_in_as_corvid_serve_does` asserts `roles` is `["editor"]` for the seeded person, beside its existing check that both servers answer `/auth/session` alike. It passed. The 34 runtime sign-in tests passed.
- Not tested: `permissions` for a person with several roles. It is the shared function's answer, which the route checks' tests hold.
