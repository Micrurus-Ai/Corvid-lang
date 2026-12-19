# A built server says which methods a path allows

**What.** From tester 4's comparison of the two servers on 0.2.6-beta.3 (readiness item 232, filed on the release branch). A built server answered a method its path does not declare with `405` and no `allow` header; `corvid serve` sends one (`allow: POST`). Measured on serve first, for every kind of path a program has: each method the path declares, in the order the program declares them, a `GET` followed by `HEAD`, joined by commas with no space (`GET,HEAD,POST`; `POST,GET,HEAD` when the `POST` route comes first). That is axum's method router, which serve uses.

**Change.** The built server's `method_not_allowed` sends the same header from each of its six `405`s: a route or an action by the methods of every route that matches the path, in program order; a sign-in route, the activity feed and the approvals by the one method each answers; a program with no routes by `GET`.

**Strengthened.** `serve_support::built_server` builds `main.cor` as a server and returns the command that starts it; `serve_on_its_own_port` already reads the built server's listening line. Eight test files each carry their own copy of this; moving them is filed on the backend roadmap.

**Found and filed.** A built server answers `/__approvals` with 404 for a program with no approvals, where `corvid serve` answers it.

**Tested.** `a_built_server_says_which_methods_a_path_allows_as_corvid_serve_does` sends fourteen requests to both servers, covering two route orders, a path parameter, an action, three sign-in routes, the activity feed and the approvals. It holds serve's answers to the expected `allow` and the built server's to serve's. It fails before the change and passes after. Not covered by the test: a program with no routes, whose 405 was checked only by reading.
