# Assistant authority (B11)

**Status:** proposal, posted for frontend review 2026-11-26. Under the grammar law, built one working day after posting unless frontend development objects. The non-grammar parts (B11-2 onward) follow the grammar slice.
**Owner:** backend and AI (Claude Code); the in-page grant and confirmation UI is frontend development's.
**Roadmap:** [B11](../backend-ai-roadmap.md), widening what [shared actions](shared-actions.md) (B10) narrowed.

## The problem

B10 lets an assistant call an action only inside its person's signed-in browser session, and every call waits for that person to confirm. That is safe, but it stops three things a real application needs:

1. An assistant that is not in the person's browser (a desktop or hosted assistant reaching `POST /mcp`) has no way to act for them.
2. An action the person is happy for their assistant to run without asking each time (`assistants: allow`) has no safe meaning yet.
3. `corvid act` and background jobs run as no one, so they refuse every action that requires a signed-in caller.

The rule B11 must keep: **an assistant acting for a person never exceeds that person's authority, never outlives what the person granted, and stops the moment either is withdrawn.**

## The proposal

### One declaration: whether a program issues delegations, and for how long

```corvid
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours
```

`delegation: up_to <duration>` is the only new line in the identity block. It says the program lets a signed-in person grant an assistant authority, and caps how long any grant may last. A token's lifetime is a consequential security policy, so there is no default: without the line, no grant can be issued and assistants act only inside the person's session, as in B10. The cap is a duration literal, written as a number and a unit as in `30 seconds`; it must be between `1 minute` and `720 hours`, so a grant can never be permanent. (The top is written in hours because a duration counts exact time and a day is not a fixed length: in a time zone it is 23, 24 or 25 hours, so `30 days` is refused as a duration everywhere in the language.)

### A grant, made by the person

A signed-in person grants an assistant authority from the page (`POST /__delegations`, with session and CSRF):

| Field | Meaning |
| --- | --- |
| `label` | What the person calls the assistant, shown in the grant list and the trace. |
| `actions` | The offered actions the grant covers, each with `confirm` or `allow` (no more than the action declares). |
| `expires_in` | How long it lasts, at most the declared cap. |

The answer carries a bearer token, shown once. It is stored only as a hash in the auth store beside sessions, bound to the person's actor and tenant. The person lists their grants (`GET /__delegations`) and revokes one (`DELETE /__delegations/<id>`). Revoking ends every request the assistant made under it that still waits for the person, recorded as revoked in their history.

### What a call with a grant may do

`POST /mcp`, `POST /actions/<name>` and `corvid act --server` accept `Authorization: Bearer <token>`. Each call is authorized as the intersection of, read fresh at the call:

1. the actions the grant names, at the mode it names;
2. the actions the source offers with an `assistants:` line, at the mode the line declares;
3. what the person may do now: their current roles and permissions against the action's `requires`.

So a grant cannot widen what the source offers, the source cannot widen what the person may do, and a role removed from the person removes it from every grant at once. An action's `Caller` is the person; the trace records the grant id and label as `surface: "assistant"`, so "which assistant did this, for whom" is answered from the trace.

### `assistants: allow`

`assistants: allow "Add a label to a card."` means an authorized assistant may run the action without asking each time. It runs without confirmation only through a grant that names it with `allow`, or inside the person's own session; every other call still waits for confirmation. `confirm` keeps its B10 meaning. An action whose body reaches `approve` keeps its `@approval` reviewer whatever the mode: allowing an assistant to start an action never skips the approval that action needs.

### Revocation

Revoking a grant, its expiry, or a change to the person's roles takes effect at the next call. A pending confirmation made under a revoked or expired grant is dropped and recorded as `revoked`; confirming it answers `410`. A call already running finishes or fails as it would for the person; stopping a running call between its writes is durable runs' work (B13), recorded there.

### The command line and workers

- `corvid act --server https://app.example --token-file grant.txt move_card --card 3` calls a running server's action endpoint with a grant, so an operator acts as themselves with the authority they granted. The local form without `--server` keeps refusing a signed-in action.
- A job enqueued by a signed-in person carries the grant id; the worker checks the grant and the person's authority when the job runs, and a revoked grant fails the job without running it (B10-4b).

### Not changed: an action without an `assistants:` line

The roadmap's earlier B11 line said omitting the exposure should be a compile error. B10 shipped the opposite, deliberately: without the line an action is people only and no assistant is told it exists. That is the repository's rule that nothing is exposed to an AI unless the source says so, and the restrictive posture needs no declaration of its own, unlike a choice between two open ones. B11 keeps it, and the roadmap line is corrected.

## Three tiers

- **Backend:** the grant store, bearer authentication, the intersection check, revocation, the trace fields.
- **Frontend:** a page to make, list and revoke grants, generated from the contract's offered actions, and the confirmation prompt (frontend roadmap).
- **AI:** an assistant receives only the tools its grant covers, typed by the contract, and every call it makes is attributable to it in the trace.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| OAuth 2.0 authorization server with scopes | A full authorization server, consent screens and refresh tokens, for a need served by one grant record. The bearer grant can later be issued through OAuth without changing what it authorizes. |
| A default grant lifetime | A token lifetime is a consequential policy; the source declares the cap, and without it no grant exists. |
| Grants that name permissions instead of actions | Permissions are coarser than what the person means ("let it move cards"), and an assistant would gain new actions whenever a permission gains them. |
| Making `assistants:` mandatory on every action | Would make every action author decide about assistants and invite a reflexive `allow`. The absent line is the safe, explicit people-only posture. |

## Slices

- [x] B11-1. Grammar: `delegation: up_to <duration>` in the identity block (bounds checked) and `assistants: allow "..."`; contract carries both. Built 2026-11-27 after frontend approval.
- [x] B11-2a. The grant store (`SessionAuthRuntime::create_delegation`, `resolve_delegation`, `list_delegations`, `revoke_delegation`), grammar-independent, so built during the review window. Built 2026-11-26.
- [x] B11-2b. `POST/GET/DELETE /__delegations`, expiry bounded by the declared cap, traced. Built 2026-11-27.
- [x] B11-3. Bearer authority on `/mcp` and `/actions/<name>`: the three-way intersection read fresh, `allow` without confirmation through a grant or session, grant id and label in the trace. Built 2026-11-27.
- [x] B11-4. Revocation: pending confirmations under a revoked or expired grant are dropped and answer `410`; tests revoke mid-flow. Done 2026-12-03. Revoking a grant ends every request still waiting under it at once (`ActivityStore::end_confirmations_under`): each is recorded as revoked in the person's history and the trace, and its confirm link answers `404` as any decided request does. A request under a grant that expired is refused with `410 grant_revoked` when someone tries to decide it; a request waits at most 15 minutes in any case. Tests: `revoking_a_grant_ends_the_requests_made_under_it` and `ending_a_grants_requests_leaves_the_others_waiting`.
- [x] B11-5. `corvid act --server --token-file`, and workers carrying the grant (B10-4b). Done 2026-12-03 as B11-5a and B11-5b below.
  - [x] B11-5a. `corvid act --server <url> --token-file <file>`, built 2026-12-03 (`act_remote.rs`): the input is checked locally through the shared decoders and encoded by `encode_json_input`, then posted to `/actions/<name>` with the grant as a bearer token, which the server authorizes as any grant call. The token goes only over `https` or to this machine, and a token file others can read is refused (on Windows by its access list, since 2026-12-03). Test: `an_operator_calls_a_signed_in_action_with_a_grant_they_made`.
  - [x] B11-5b, decided 2026-12-03: work done as a person runs on the server, not in the local job queue. `corvid act --server` starts it as a run with the person's grant, durable when the action is durable, so it works in the background, survives restarts and is checked against the grant and the person's authority at every step. `corvid jobs enqueue` of a signed-in action is refused, naming that command. Considered: carrying the grant id into the local queue, with `corvid jobs run` opening the server's auth store to check it. Rejected, because it is a second place that holds a person's authority, outside the server that revokes it, and a second way to do what a run already does.
  - [x] Check a token file's Windows access list as the Unix mode is checked. Done 2026-12-03: `corvid_runtime::private_file::others_can_read`, beside the private-directory code in `held_upload_windows.rs`.

## Non-scope

- Stopping a call that is already running between its writes: durable runs (B13).
- Assistants acting for many people, or for a tenant rather than a person.
- Outside assistants discovering a deployed app's actions without a person's grant (B26 builds on this).
