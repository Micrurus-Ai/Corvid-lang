### A saved form answers a real redirect

**Why.** The fifth of the seven limits the owner asked to remove before private testing (market readiness item 133, slice 3). A route that moved the browser on with `ui.redirect_page` answered `200` and a document with a refresh in it. A browser followed it. A program posting the same form expected `303 See Other` and a `Location`, and got HTML.

**What this change does.**
- A page made by `ui.redirect_page` carries a mark. `corvid serve` answers a marked page `303 See Other` with its destination in `Location`. The page is still the body, for a reader that follows neither the header nor the refresh.
- Only an address of this application is sent in `Location`. A destination on another site stays a document, answered `200`.
- New file `serve_cmd/moved_on.rs` holds the reading of the mark.

**Decisions.** In the proposal's amendment: no new word in source, since the route already says "moved on"; the application's own addresses only, because a redirect header to a computed address is an open redirect; `303` for every method.

**Using all three tiers.** The backend's one answer now serves a page's browser and an API's client alike. An assistant calls actions and is not redirected.

**Narrowed for now.** The OpenAPI document does not list `303` among a route's answers; filed with item 133.

**Tested.** The book's saved-form test: the post is answered `303` with `Location: /search?term=owls&limit=5`, the term is saved once, and the address answers the search. Unit tests for the mark: a marked page gives its destination as written; an unmarked refresh and five spellings of another site give none. The browser-views tests, the examples and the book test pass.

**Not tested.** A real browser reloading after the redirect; the earlier measurement was with the document alone, and a `303` is what browsers were built for. `scripts/verify_trail_itinerary.py`, changed to follow the redirect, is hand-run and was not run.
