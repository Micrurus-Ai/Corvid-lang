# 2026-12-11: a signed-out browser is sent to sign in

A page that needs a signed-in person needs no sign-in link or redirect of its own:

```corvid-fragment
route GET "/" -> html requires permission("board.view"):
    return board_page(actor)
```

Open it in a browser with nobody signed in and you are taken to the app's sign-in. With `corvid serve --dev-sign-in` that is the local sign-in page, so a new project can be opened at `/` straight away.

- One provider in the `identity` block: the browser is redirected to it.
- Several providers: a page lists a sign-in link for each, and you choose.
- A form posted while signed out gets the page with the link, not a redirect, because its input was not saved.
- A program calling the route still gets `401` with `{"error":"authentication required"}`.

After signing in you land on `/`. Returning to the page you first asked for is planned.
