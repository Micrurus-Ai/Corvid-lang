# Signing in returns a person to the page they asked for

2026-12-17. Market readiness items 113 and 165 (third part). Design: [docs/proposals/sign-in-returns-to-the-page-asked-for.md](../docs/proposals/sign-in-returns-to-the-page-asked-for.md).

## What was done

- A signed-out page load is sent to `/auth/<provider>/login?next=<the page>`, path and query. A posted form's sign-in links carry the page the form was on. "Sign in as someone else" on a refused page carries the refused page.
- The login keeps `next` in a cookie scoped to `/auth` (`corvid_return_to`, `HttpOnly`, `SameSite=Lax`, ten minutes, `Secure` with the session cookie), when it passes `sign_in::answers::return_path`. The development sign-in page keeps it too, when reached directly.
- The completed sign-in (`sign_in::answers::signed_in`, which the callback and the development page both use) goes to the kept page, checked again, and clears the cookie. With none, it goes to `CORVID_POST_LOGIN_REDIRECT` as before.
- The built server reads `next` from the login's query and passes the callback its cookie. Both servers answer from the same `corvid_runtime` code, so the rules are written once.
- The built server now hands its runner the request's path with its query, for `next`. Its failure log still records the path alone.

## Why this form

The proposal compares the cookie with a column in the sign-in state store (a schema change for a ten-minute value), carrying the page in `state` (which would show it to the provider) and reading `Referer` at the callback (which is the provider's site there).

## Tested

- `sign_in::answers` unit tests:
  - a page kept at login is returned to and cleared;
  - with no page, the configured page;
  - `https://`, `//`, `/\`, `/auth/...`, a control character and an empty `next` are never kept;
  - a forged cookie naming another site is not followed.
- `serve_dev_sign_in::signing_in_returns_to_the_page_asked_for`: by the app's sign-in link, and by the development page reached directly, the person returns to the page; another site is never kept.
- `native_routes`: `a_browser_is_answered_alike_by_both_servers` now expects `?next=` on both servers, including a page with a query. `a_built_server_answers_sign_in_as_corvid_serve_does` checks both servers keep the page in the same cookie and refuse another site.
- `signed_out_browser_goes_to_sign_in`, updated for `?next=`.

- `scripts/verify_dev_sign_in_page.py` (new), in Chromium. A signed-out visit to `/cards` is sent to the development page with `?next=%2Fcards`. The checks:
  - every control has a name a screen reader says, and the keyboard reaches each one;
  - focus shows where it is;
  - text is at 4.5:1 or better;
  - signing in from the keyboard alone lands back on `/cards`.

  This is also the browser check market readiness 5a asked for. It ran once, by hand; no workflow runs it.

## Not tested

- A full sign-in through a real provider. The callback's use of the cookie is held by the unit tests of the shared code both servers call. Neither server test can complete an OAuth exchange.
