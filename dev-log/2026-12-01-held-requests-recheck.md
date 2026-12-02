# 2026-12-01: An approval re-checks the person who asked (durable held requests HR-2)

**What shipped.**
- **The requester is checked again at approve time.** Before a held request runs, `POST /__approvals/<id>/approve` reads the requester's roles fresh against the route's or action's `requires`, through `authorize_stored_actor`, the check durable runs make before every run, and audits the decision. A requester who has lost the authority gets `403 requester_lost_access`, and the request does not run. Before, the reviewer's yes ran the request with the authority the requester had when they asked, possibly days earlier, before a restart.
- **A startup warning:** an app whose routes or actions can wait for approval warns when it starts without `CORVID_SERVE_DATA_DIR`, because a restart then loses every pending approval and its held request. The startup summary now names held requests among the durable state.
- **Test:** `serve_held_requests::a_requester_who_lost_access_has_their_held_request_refused`. The editor asks, their `editor` role is revoked, and the reviewer's approve answers `403`.

**Decision.** The check uses the policy of the entry point whose handler the held request names (`held_entry_point`), so a route and an action are judged by their own `requires`, as when the request first arrived.
