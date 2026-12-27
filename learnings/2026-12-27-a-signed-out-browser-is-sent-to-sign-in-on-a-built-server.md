# A built server sends a signed-out browser to sign in

A built server started with `--dev-sign-in` now sends a browser that is not signed in to the development sign-in page, as `corvid serve --dev-sign-in` does. Opening a page that needs a signed-in person goes to `/auth/dev?next=/that-page`, and signing in comes back to it. A form posted while signed out, the approvals page, and a page the signed-in person may not see each offer a link to sign in, or to sign in as someone else.

Before, the built server answered with a page that said "Unauthorized" and offered only "Back".
