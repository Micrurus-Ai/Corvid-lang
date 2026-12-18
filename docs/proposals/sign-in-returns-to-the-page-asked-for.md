# Signing in returns a person to the page they asked for

Market readiness items 113 and 165 (third part): after signing in, a person lands on `/` and not on the page they asked for.

## The problem

A signed-out person who opens `/orders/7` on a page that `requires authenticated` is sent to sign in, and that part works. When they come back from the provider, or from the development sign-in page, they land on `/` (or on `CORVID_POST_LOGIN_REDIRECT`). They then have to find `/orders/7` again. A link in an email, a bookmark and a shared address all lose their place.

## The design

Nothing changes in the program's source. The server remembers the page across the round trip:

1. A page load refused for want of a session is sent to `/auth/google/login?next=/orders/7`: the page it asked for, path and query. A form posted with nobody signed in links to the same address, with the page the form was on.
2. The login step reads `next`, keeps it only when it is a path on this server, and puts it in a short-lived cookie scoped to `/auth`:
   - `corvid_return_to`, `Path=/auth`, `HttpOnly`, `SameSite=Lax`, `Max-Age=600`, and `Secure` when the session cookie is.
3. The step that completes sign-in (the provider's callback, or the development sign-in page's form) reads the cookie, sends the person there, and clears it. With no cookie, or with one that does not pass the same check, it is `CORVID_POST_LOGIN_REDIRECT` as today.

A path passes when it starts with one `/`, is not under `/auth/`, and has no backslash and no control character. A full address, `//host` and `/\host` never pass, so the cookie can never send a browser to another site.

Both servers answer from the one copy, `corvid_runtime::sign_in::answers` and `corvid_runtime::browser_answers`. The built server already hands each sign-in request's query string and cookie to that code.

## Alternatives

- **A column in the sign-in state the database keeps.** It is single-use and expires, as this needs. But it is a schema change to the authentication store for a value that only lives ten minutes. A cookie scoped to `/auth` does the same without a migration, and is never sent to the application's own routes.
- **Carry `next` through the provider in `state`.** `state` must be random and unguessable, and its value is checked against the stored row. Putting the page in it would leak it to the provider.
- **Read `Referer` at the callback.** At the callback it is the provider's site, and it is not sent at all under a strict referrer policy.

## Three tiers

- **The backend:** nothing new to declare; a route's `requires` is what sends a person to sign in, as today.
- **The interface:** the generated page gets this for free. No page has to carry a return address.
- **An assistant:** none. An assistant calls declared actions with a token, never through a browser's sign-in.

## Stability

What a correct program does is unchanged. The only visible difference is where a person lands after signing in: on the page they asked for, instead of `/`. `CORVID_POST_LOGIN_REDIRECT` is still used when there is no page to return to.

## Tests

- The answers: `next` kept and cookied; refused forms of `next` (`https://evil.example`, `//evil.example`, `/\evil`, `/auth/google/login`) give no cookie; the completed sign-in goes to the cookie's page and clears it; no cookie goes to `CORVID_POST_LOGIN_REDIRECT`.
- Both servers: a signed-out page load is sent to the login address with `next`, on `corvid serve` and on a built server alike.
- The development sign-in page returns to the page asked for.
