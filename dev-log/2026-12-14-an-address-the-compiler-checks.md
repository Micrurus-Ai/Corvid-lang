### An address the compiler checks

**Why.** Market readiness item 133, slice 2. After a form is saved the browser is moved on to a page, and that page's address was a string the author built: `"/"`, or `"/search?term=" + term` encoded by hand. Nothing checked that the route existed or that the values fit its query.

**What this change does.**
- `address_for("GET /search", values)` is the address of a declared route with its query written from the route's own query record: `/search?term=owls&limit=5`. `address_for("GET /")` is the address of a route that reads no query.
- The checker holds it as it holds a form's target: the route is declared in this module, is a `GET` with a fixed path and no body, and the values are exactly its query record. Each mistake has its own message.
- The interpreter writes each field in declared order with the text a form sends (`field_text`, the one copy), percent-encoded.
- The book's form example moves on to `address_for("GET /search", body)`, and its test reads that address and lands on it.

**Decision: `address_for`, not the `redirect_to` the proposal named.** Recorded as an amendment to the proposal. A checked address composes: it serves a redirect, a link, or any place a page names its own program. `redirect_to` would have checked only a redirect, and would have needed the redirect document a second time in the runtime beside `ui.redirect_page`. A real `303` (slice 3) is still to come and will take an address made this way.

**Simpler forms considered.** `ui.link_to(...)` and `ui.redirect_to(...)` in the standard library: the library cannot see the program's routes, and the check is the point. A method on the route literal: a route is not a value. `address_for` sits beside `form_for` and `button_for` and reads the same way.

**Using all three tiers.** The backend knows every route and its query record, so a page's link is checked like a call: rename a route or a query field and every address that used it is an error. The page gets links and redirects that cannot be dead. An assistant does not follow links; it calls actions.

**Found and strengthened.** A native build refused a builtin written as a function by an internal name: "program calls `route_form` on `String`". It now names the function as written (`form_for`, `button_for`, `address_for`, `range`), from one table in `corvid-types`.

**Narrowed for now, each refused by name and filed with item 133:** a path with a part to fill in (`/notes/{id}`), a route of another module, and native builds.

**Tested.** A new driver test file: the address for a query with a choice field, a value holding `& = ? #` and a space, and a route with no query; seven refusals (unknown route, wrong record, query left out, values not read, a `POST`, a path parameter, a computed route); the native refusal's wording. The book's saved-form test, the form tests, the book test and the checker's 596 tests pass. The function reference is regenerated.

**Not tested.** In a real browser: the redirect to an address with a query (the earlier browser measurement was to `/`). The callers graph does not yet list an `address_for` as a use of its route.
