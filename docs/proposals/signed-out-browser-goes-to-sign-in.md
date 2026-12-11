# A browser with nobody signed in goes to sign in

Status: built 2026-12-11. Market readiness item 109; [breadth test](../launch/breadth-test.md) finding 15.

## What was wrong

A page that needs a signed-in person is declared in one line:

```corvid-fragment
route GET "/" -> html requires permission("board.view"):
    return board_page(actor)
```

A first visitor who opened it was shown "Unauthorized, authentication required" and a link "Back" that led to the same page. Nothing said where to sign in. The app already serves a sign-in route for each provider its `identity` block names, so the server knew the answer and did not give it.

## What changes

Nothing is written in source. The server already knows which providers the `identity` block declares, so:

| Who asks, with nobody signed in | Answer |
| --- | --- |
| A browser loading a page, in an app with one provider | `303` to `/auth/<provider>/login` |
| A browser loading a page, in an app with several providers | a `401` page with a "Sign in with …" link for each |
| A browser that posted a form | a `401` page with the sign-in link or links |
| A program (no `text/html` in `Accept`) | the same `401` JSON as before |

Under `corvid serve --dev-sign-in` the provider's route already leads to the local sign-in page, so the same answer works on a developer's own computer with no account.

A browser is told apart from a program by the rule already used for failure pages: it lists `text/html` in `Accept`.

## Alternatives considered

- **A `sign_in:` line on the route or the server naming the page to send people to.** More to write for the answer the compiler already has. An app with its own sign-in page can link to the provider routes from it; a declared custom landing page can be added later without changing this default.
- **Always show a page with a link, never redirect.** One more click on every first visit for the common case of one provider.
- **Redirect when there are several providers, to the first one.** That chooses an identity provider for the person. Refused: the page lists them and the person chooses.
- **Redirect a posted form.** The form's input would be lost silently and the post not repeated. A page that says to sign in is honest about that.

## Not in this slice

- **Coming back to the page that was asked for.** After signing in, the person lands where sign-in always sends them (`/`). Carrying the asked-for path through sign-in needs it checked as this server's own path at both ends; filed as item 113.
- **Signed in but not allowed (`403`).** Still the plain failure page.

## Across the tiers

- **Backend:** one identity declaration drives the route check, the sign-in routes and now the answer to a signed-out browser.
- **Frontend:** a protected page needs no sign-in link or redirect code of its own.
- **Assistant:** unchanged by design. An assistant calls with a grant, not a browser, and keeps the `401` it can read.
