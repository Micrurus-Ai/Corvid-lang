### An address with a part to fill in

**Why.** The second of the seven limits the owner asked to remove before private testing (market readiness item 133). `address_for` checked an address of the program's own route, but refused any path with a part to fill in. `/notes/{id}` is the link every application has, to one thing by its key, so a developer went straight back to building the string by hand.

**What this change does.**
- After the route come the parts of its path, in the order the path names them, then the values of its query when it reads one: `address_for("GET /notes/{id}", note.id)`, `address_for("GET /shelves/{shelf}/notes/{id}", shelf, id, search)`.
- Each part is checked against the type the path declares. What follows the route must be exactly what the route takes; the message writes the call out, for example ``takes its path's `id`: `address_for("GET /notes/{id}", id)` ``.
- A part is encoded so that it stays one part: a `/` or `?` inside a value cannot change which page the address means.
- An empty part is refused when the address is made. `/notes/` is the address of another page.

**Decisions.**
- Parts are given by position, in the path's order, not as a record. The route literal is in the same call, so the reader sees `{shelf}` and `{id}` and the two values beside them; a record would be a second declaration of the path.
- An empty part is a run-time refusal: whether a `String` is empty is not known when the program is checked.

**Using all three tiers.** The backend's route declaration is the one definition; the page's link is checked against it like a call; a coding assistant asking what uses a route can be told. An assistant acting for a person does not follow links.

**Tested.** The address tests: a part alone, a part holding a space, a slash and a question mark, two parts with a query, an empty part refused, each wrong number of values with its message, a part of the wrong type. The earlier cases still hold. The book's saved-form test and the book test pass.

**Not tested.** A part that is a choice or a number through a running server; the checker takes any type a path may declare and the interpreter writes it as a form would.
