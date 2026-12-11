### A browser with nobody signed in is sent to sign in

**Why.** Market readiness item 109 and breadth-test finding 15: opening the board signed out showed "Unauthorized, authentication required" and a link back to the same page. The server serves a sign-in route for every provider the `identity` block names and did not point to it.

**What changed.** In the one place a browser's failure becomes a page, a `401` now answers with where to sign in: a `303` to the provider's sign-in when a page is being loaded and the app has one provider, otherwise a `401` page with a link per provider. A program still gets the `401` JSON. Nothing is written in source.

**Decisions.** The alternatives are in the [proposal](../docs/proposals/signed-out-browser-goes-to-sign-in.md).
- *Several providers: the person chooses.* Redirecting to the first would pick an identity provider for them.
- *A posted form is not redirected.* Its input would be lost without a word; the page says to sign in.
- *Landing on `/` after sign-in stays for now.* Carrying the asked-for path through sign-in has to be checked as this server's own path at both ends; filed as item 113.

**Three tiers.** Backend: one identity declaration drives the route check, the sign-in routes and this answer. Frontend: a protected page needs no sign-in link of its own. Assistant: unchanged on purpose; it keeps the `401` it can read.

**Tested.** Three tests on a real server: a browser loading a page is redirected and the link ends at a page that answers `200`; a posted form gets the page with the link and no "Back"; a program gets the JSON `401` with no redirect. A unit test holds the several-providers case (a page, never a redirect) and the no-provider case.

**Not tested.** A real provider's sign-in was not followed, only the development sign-in. The several-providers page is unit-tested, not served.
