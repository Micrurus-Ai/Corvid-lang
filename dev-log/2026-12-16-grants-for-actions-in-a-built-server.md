### A built server runs an action for an assistant with a grant

**What it does.** A call to `POST /actions/<name>` on a built server that carries a person's grant (`Authorization: Bearer`) is admitted as `corvid serve` admits it, where it was `501 grants_not_built`. Issue #659.

**How.** The server passes the one `Authorization` header's token to the runner on the line of standard input that carries the call's other credentials, never in the environment. The runner checks it with `route_policy::enforce_grant`, the check serve makes: the grant is live, its person still exists in its tenant, and the person's roles, read fresh, meet the action's `requires`. Then the rule serve applies: the grant names the action at `allow` and the source offers it with `assistants: allow` (the runner's table now carries the action's `assistants` mode). The handler's `Caller` is the person. The call's record and its `action` event name the assistant: the grant's id and label.

**Decisions.**
- *A grant that needs confirmation is `501 confirmations_not_built`, not serve's `403 confirmation_required`.* Serve's answer tells the assistant to ask through `/mcp`, which a built server does not serve; sending it there would be a wrong direction under the same code.
- *A grant is checked whatever the action requires,* as under serve: an action that `requires anyone` still refuses an unknown token with `401`, and a program with no `identity` block answers `401`.
- *Grants are made under `corvid serve`.* The built server reads the store; `/__delegations` there is filed in the proposal.

**Single source.** `not_granted`'s words moved to `corvid_public_json::action_input_refusals`, which serve's `actions.rs` now calls. The runner's session check and grant check share one way to open the store and name the audit record (`session_store`, `authorization_trace`).

**Three tiers.** The same typed action now runs for a page's form, a backend's JSON client and an authorized assistant on a deployed binary, with one permission check and one record the person reads.

**Proof.** `a_built_server_runs_an_action_for_an_assistant_with_a_grant_as_corvid_serve_does` in `crates/corvid-cli/tests/native_routes.rs`: one grant, both servers; a granted call (200, run as the person), an action the grant does not cover (403), an unknown token (401), the confirm case, the record as the assistant's from both, and 401 from both once the grant is revoked.
