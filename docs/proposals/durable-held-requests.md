# A request held for approval survives a restart

**Problem.** When a request reaches `approve`, `corvid serve` queues an approval, which is durable under `CORVID_SERVE_DATA_DIR`, and holds the request itself, its agent and arguments, in process memory (`pending_invocations`). After a restart, a deploy or a crash, or on another replica, the approval is still pending but its request is gone. Approving it answers `409 no_pending_invocation`, and the person must send the request again. Every reference app, and every app with an irreversible write, hits this on its first deploy.

## The design

A held request is stored beside the approval it waits for, in the same data directory, and read back at approve time.

```text
held_requests(approval_id PRIMARY KEY, agent, args_json, requester_actor, tenant, created_ms)
```

- **Arguments are stored as public JSON** (`corvid_vm::value_to_json`) and read back with each parameter's declared type (`json_to_value` against the agent's IR parameters). This is the same encoding durable action runs use for their input. A program edited between hold and approve so that the agent or its parameter types changed is refused with `409 held_request_changed`, naming the agent; the old request never runs against new code.
- **A request with an argument that cannot be written to disk is refused when it would be held,** never stored as something else. Such arguments are a `Secret` (public JSON writes a redaction marker, so the request would come back without its secret) and a held upload. The route answers `422 cannot_hold`, naming the parameter, and no approval is queued. This is the design, not a narrowing: a secret must not be written to the approval store.
- **The requester's authority is checked again at approve time,** as durable runs check it before every run. If the requester has lost the route's `requires` since asking, the approval answers `403 requester_lost_access` and the request does not run.
- **Without a data directory,** the store is in memory, as the approval queue already is. That is the existing behavior and stays opt-in (`CORVID_SERVE_DATA_DIR`).
- **The deploy generator** keeps requiring the operator to name the data directory. It is never set silently, which the serve comments already promise, but a program that can reach `approve` gets a startup warning when no data directory is set: approvals then do not survive a restart.

## Alternatives considered

- **Keep requests in memory and document it.** That is today's behavior, and it breaks every first deploy.
- **Store the raw HTTP request and replay it.** The replay would run every check again, but the route's checks might now answer differently: a body that was valid could be refused, or a different approval created. Storing the typed arguments keeps the approved thing exactly what was asked for.
- **Encrypt secrets into the store.** Possible later, under the data-key machinery tables already use. It is not needed to fix the common case, and refusing is safe meanwhile.

## Across the tiers

- **Backend:** one durable record ties an approval to what it approves.
- **UI:** an approval inbox shows requests that survive a deploy, and the `409` that confused reviewers goes away.
- **AI:** an assistant's proposed action that needs approval survives the same restart, so a person can approve it tomorrow.

## Slices

- **HR-1:** the store, writing on hold and reading on approve, the type check against the current program, and the `cannot_hold` refusal. Test: hold, restart serve, approve, and the request runs.
- **HR-2:** the requester re-check, and the startup warning when a program can reach `approve` with no data directory.
- **HR-3:** expiring an approval, or denying it, deletes its held request, so nothing is kept longer than its approval.

## Non-scope

- **Holding a `Secret` argument** (see alternatives).
- **Moving held requests between replicas** beyond the shared data directory they already read.
