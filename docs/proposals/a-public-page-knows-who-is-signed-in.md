# A public page knows who is signed in

**Status:** proposed 2026-12-17. Market readiness item 160, its second half; the first half (#759) gave `actor` where nobody is signed in its own error, E0342. No new syntax: it gives a meaning to `actor` in a route that already says `requires anyone`. The built server's half is the macOS session's, designed here so both halves run the same program.

## The problem

A page anyone may open cannot tell whether someone is signed in. So the most common header on the web, "Signed in as Ana" or a "Sign in" link, cannot be written on a public page. A tester tried `actor` there and was told it is not defined; since #759 they are told to require a signed-in person, which turns the public page into a private one.

## The design

A route that says `requires anyone` lets everyone in, and now also learns who they are, if anyone:

```corvid
server shop:
    route GET "/" -> html requires anyone:
        return match actor:
            Some(person) -> "<p>Signed in as " + person.id + "</p>"
            None -> "<p><a href=\"/auth/google/login\">Sign in</a></p>"
```

- In a `requires anyone` route, `actor` is an `Option<Actor>`: `Some` with the signed-in person when the request carries a valid session, `None` when it carries none or one that has expired. The person is the same `Actor` a `requires authenticated` route gets.
- A route with no `requires` line still has no `actor`, and E0342 now says both ways: `requires authenticated` for a page only signed-in people may open, or `requires anyone` for a page everyone may open that wants to know who is there.
- **A request that changes something** (any method but `GET` and `HEAD`) and carries a session must also carry the CSRF token, as a `requires authenticated` route demands; without it the request is refused, `403`, by the same check. Otherwise a page on another site could make a signed-in person's browser post to a public route that acts on who they are. A request with no session is let in, with `actor` as `None`.
- Nothing is exposed that was not before: the route reads the session the browser sent to this site.

## Why this form

- **The source already says it.** `requires anyone` is the written decision that a route is open; knowing who is there, when anyone is, is what an open page with a header needs. A route with no line stays as it is, so no route starts reading sessions by silence (no hidden defaults).
- **The type tells the reader.** `actor` is an `Actor` where one is required and an `Option<Actor>` where one may be present, and the checker makes the page handle `None`.
- **One obvious way.** No second name for the signed-in person.

Considered and left:
- A new name, such as `signed_in`, in every route. That gives a second name for the same person, and every route would read sessions without saying so.
- `requires anyone or authenticated`. It is longer, and means what `requires anyone` with an optional person already says.
- Making `actor` optional in every route without `requires`. A route that says nothing would start reading sessions by silence.

## The three tiers

- **Interface:** the page shows "Signed in as …" or "Sign in" from one route, with no script.
- **Backend:** one session check, the one `requires authenticated` uses, run without refusing when there is no session.
- **AI:** an assistant calls actions, not pages; nothing here changes what it can see or call.

## Both servers

`corvid serve` runs the route policy check before the handler; for `requires anyone` it reads the session, the CSRF token on a changing method, and passes `Some(actor)` or `None`. A built server's route runner receives the person from its server the same way it receives a required one, as an optional value (`route_runner_exports`). The macOS session builds that half. One test serves the same program from both and asks the page signed out, signed in, and with a session and no token on a `POST`.

## Stability

An addition: `actor` in a `requires anyone` route was an error (E0342) and now has a meaning. No program that built before changes.

## Slices

1. `corvid serve`, the checker and the resolver, with E0342's message naming both ways; the guide and the book's section on `actor`. The built server refuses such a route by name until slice 2.
2. The built server's half (the macOS session), and the test that runs both. Built 2026-12-17: the runner reads the session through the same `optional_session` and hands the handler `None` or the person; `crates/corvid-cli/tests/native_routes.rs` asks both servers signed out, signed in, and with a session and no token on a `POST`.
