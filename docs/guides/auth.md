# Auth and approvals

Sign-in and approvals are declared in source: an `identity` block
says how people sign in and which roles exist, `requires ...` on a
route or an action says who may call it, and `@approval(...)` on a
route says who may approve what it asks for. The book's
[Approve](../book/08-approve.md#a-person-approves-it-approval-on-a-route)
chapter walks through one route from request to approval. This guide
covers the stores, the command line and the host API beneath them.

Not in the language: `auth Name:`, `tenant Org { ... }` and
`approval Name:` declarations, and an `await_approval` statement.

## The `identity` block

One `identity` block says how people sign in to the application and what
they may do. The smallest one that compiles:

```corvid
identity office:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("office")
    roles:
        member: "shelf.view"
```

The name after `identity` is yours. Each line under it:

| Line | What it decides | Allowed values |
| --- | --- | --- |
| `provider` | Who checks a person's password. Corvid never sees it. Write one line for each provider people may use. At least one is required. | `google`, `github`, `microsoft`, `apple`, `discord`, `slack`, or `oidc "<address>" as <name>` for any other provider that speaks OpenID Connect |
| `provisioning:` | What happens the first time a person signs in. Required, with no default, so an application is never open to everyone by accident. | the three lines below |
| `first_login:` | Who may sign in for the first time. | `open`: anyone with an account at the provider. `invited`: only people you invited with `corvid auth invite`. |
| `tenant:` | Which organisation's data a new person belongs to. | `fixed("name")`: everyone is in one organisation. `from_invitation`: the organisation the invitation names (needs `first_login: invited`). `from_claim("claim") allow "a, b"`: a value the provider sends, accepted only when it is on your list. |
| `default_role:` | The role a person gets on an `open` first sign-in. Optional; without it a new person has no role. An invited person gets the invitation's role. | a role declared under `roles:` |
| `roles:` | Each role and the permissions it grants. The permission names are your own; `requires permission("shelf.view")` on a route or action asks for one. One name is Corvid's: `approvals.decide` lets a role approve what others ask for. | `name: "permission, permission"`, one line a role |
| `session:` | How long a person stays signed in, and the cookie's settings. Optional: left out, the cookie is `secure`, `http_only` and `same_site: lax`. | `lifetime: 12h` (`s`, `m`, `h`, `d`); `same_site: strict`, `lax` or `none`; `secure`, `http_only` and `rotate_on_privilege_change`, each `true` or `false` |
| `linking:` | Whether a person who signs in with a second provider under the same email may be offered to join the two accounts. Optional; left out, never. Accounts are never joined without the person confirming. | `email_match: never`, or `email_match: verified_domain` with `verified_domains: "example.com"` |
| `delegation:` | How long a person may let an assistant act for them. Optional; left out, nobody can grant an assistant anything. | `up_to` and a time from `1 minute` to `720 hours`, as in `delegation: up_to 8 hours` |
| `encryption:` | The key that seals what the block stores. Needed only when a provider keeps a token. | `key(secret("NAME"))`, where `NAME` is an environment variable holding a key from `corvid keys new` |

A provider can keep the person's token, so the program can act for them at
that provider. Write it as a block under the provider:

```corvid skip
    provider github:
        keep_token: scopes("repo")
```

Add `, refreshed` after the scopes to renew the token when it runs out.
[The backend guide](backend.md) says how a program reads a kept token.

Three things the compiler refuses, each with a message that names the fix:

- **No `provisioning:`.** "First-login policy required": the block declares providers and does not say who may sign in the first time.
- **A weaker cookie written quietly.** `secure: false`, `http_only: false` or `same_site: none` is refused unless the same `session:` block also carries `insecure_opt_out: true`.
- **`first_login: approval_required`.** The word is read so the message can say it is not built yet; use `open` or `invited`.

**To serve the program,** each provider needs the client id and secret its
own console gave you, in the environment:
`CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`,
with the provider's name in place of `GOOGLE` for another. To try the
application on your own computer without registering it anywhere, see
[`--dev-sign-in`](#trying-an-app-locally-corvid-serve---dev-sign-in) below.

**Where the person is in your code.** Inside a route that `requires` a
signed-in person, `actor` is that person: `actor.display_name`,
`actor.permissions`. An action takes a parameter of type `Caller`, which
Corvid fills in. A route with no `requires` has no `actor`.

**A public page that knows who is there.** A route that says `requires
anyone` lets everyone in, and its `actor` is an `Option`: `Some(person)`
when someone is signed in, `None` when nobody is. One page can then show
"Signed in as ..." or a sign-in link:

```corvid skip
route GET "/" -> html requires anyone:
    return match actor:
        Some(person) -> "Signed in as " + person.id
        None -> "<a href=\"/auth/google/login\">Sign in</a>"
```

A request that changes something (a `POST`, say) and carries a session
must also carry the CSRF token, as on a route that requires a signed-in
person; without it the request is refused. A route that never reads
`actor` is unchanged. Today this runs under `corvid serve`; a server
built with `corvid build --target=server` refuses such a route by name
until it can pass the person too.

## What ships today

The runtime auth surface:

- **JWT verification** (`crates/corvid-runtime/src/jwt_verify/`) —
  real RSA signature checks, `kid` resolution against a JWKS, `alg`
  enforcement (refuses `none`), expiry validation, configurable
  `iss` / `aud` matching. Backed by `jsonwebtoken`. Adversarial
  tests for `kid` downgrade, `alg: none` injection, expired tokens,
  missing signatures all green.
- **API key store** (`crates/corvid-runtime/src/auth/api_keys.rs`)
  — Argon2id-hashed at rest, scope fingerprint, tenant scoping,
  revocation + rotation. Plaintext leaves Corvid memory exactly
  once (at issue time, echoed to the operator).
- **OAuth callback state** (`crates/corvid-runtime/src/auth/oauth.rs`)
  — PKCE-required, single-use, tenant-scoped, expiry-bound. Used
  by Phase 41 connectors (Gmail, Slack, MS365, etc.).
- **Session store** (`crates/corvid-runtime/src/auth/sessions.rs`)
  — rotation on privilege change, expiry, revocation, cross-tenant
  refusal.
- **Approval queue** (`crates/corvid-runtime/src/approval_queue.rs`)
  — create / list / inspect / approve / deny / expire / comment /
  delegate / batch, with audit + trace events on every transition.

## A browser with nobody signed in

A page that needs a signed-in person needs no sign-in link of its own. When a browser asks for one with nobody signed in:

- loading a page in an app with one provider goes straight to that provider's sign-in (`303` to `/auth/<provider>/login`);
- with several providers, or after a posted form, the browser is shown a page with a sign-in link for each provider, and the person chooses;
- a program calling the same route (no `text/html` in `Accept`) gets the `401` JSON it always did.

After signing in the person lands on `/`. Returning to the page that was first asked for is planned.

## Trying an app locally: `corvid serve --dev-sign-in`

A program with an `identity` block needs each provider's client id and secret to be served. To try it on your own computer without registering an application with a provider, start it with the flag:

```sh
corvid serve main.cor --dev-sign-in
```

Open `/auth/dev` (the app's own sign-in link leads there too), type a name, tick the roles you want from the ones the `identity` block declares, and you are signed in with an ordinary session. Sign in under a second name to be a second person, for example to review an approval the first one asked for.

The page signs anyone in as any role, so:

- only the flag turns it on; no environment variable or source setting does;
- the server refuses to start with it unless it listens on `127.0.0.1` or `[::1]`, and refuses when `CORVID_PUBLIC_URL` names another host;
- the page answers only requests addressed to this computer;
- users and sessions made this way are kept in memory, even when `CORVID_SERVE_DATA_DIR` is set, so none can exist in a store a real run opens. Invitations and `corvid auth grant` are not seen while the flag is on.

A provider whose credentials are set keeps working beside the page. Signing in on this computer works in every browser, Safari included, with this page or with a real provider. Where the server is reached over plain HTTP on this computer only (it listens on `127.0.0.1`, `[::1]` or `localhost`, and `CORVID_PUBLIC_URL` is unset or is an `http` address of this computer), the session cookie is not marked `Secure`, because Safari returns a `Secure` cookie only over HTTPS. `corvid serve` says so when it starts. A server that listens on any other address, or whose `CORVID_PUBLIC_URL` is an `https` address, marks the cookie as always.

## CLI

Initialise the auth + approval stores (idempotent — safe to re-run
on every deploy):

```sh
corvid auth migrate
```

API keys for service actors:

```sh
corvid auth keys issue --key-id <id> --tenant <tenant> --service-actor <actor> --raw-key <key>
corvid auth keys rotate --key-id <id> --tenant <tenant> --service-actor <actor> --new-key-id <new-id> --new-raw-key <new-key>
corvid auth keys revoke --key-id <id>
```

**A served route does not take an API key yet.** These commands keep keys in the store (hashed, scoped to a tenant, revocable), and nothing in `corvid serve` reads one from a request: whichever header you send a key in, the route answers `401`. Do not issue a key expecting to call a route with it. Service-to-service calls with a key are on the [roadmap's list](../launch/market-readiness.md) (item 95).

## What a served route accepts

A route or action that names a permission (`requires permission("...")`) accepts a caller in one of two ways.

**A signed-in person.** The browser sends the session cookie, `corvid_session`. A request that changes something (a `POST`, `PUT`, `PATCH` or `DELETE`) must also carry the session's CSRF token: the value of the `corvid_csrf` cookie, repeated in the `X-CSRF-Token` header or in a form's `corvid_csrf` field. A form made by `form_for` or `button_for` fills the field in by itself.

```sh
# an action is a POST, so it carries both cookies and the token in the header
curl http://127.0.0.1:8080/actions/list_cards -X POST \
  -H 'content-type: application/json' \
  -b 'corvid_session=<session>; corvid_csrf=<token>' -H 'X-CSRF-Token: <token>' \
  -d '{}'
```

Without a session the answer is `401`; with a session and no token on a request that changes something it is `403`, and the message says how to send the token.

**An assistant a person has granted authority.** When the program declares how long a grant may last (`delegation: up_to` in its `identity` block), a signed-in person can grant an assistant some of the actions offered to assistants, with `POST /__delegations`. The answer carries a token, shown once. The assistant sends it as `Authorization: Bearer <token>`. Each call is checked against what the grant names, what the source offers to assistants, and what the person may do at that moment; revoking the grant (`DELETE /__delegations/<id>`) stops it at once.

Nothing else is accepted: there is no API key header and no basic authentication.

Approval queue management:

```sh
corvid approvals queue --tenant <tenant>            # list pending approvals
corvid approvals inspect <id>                        # one approval + audit trail
corvid approvals approve <id> --actor-id <reviewer>  # approve
corvid approvals deny <id> --actor-id <reviewer> --reason <text>
corvid approvals expire <id>                         # expire a stale approval
corvid approvals comment <id> --actor-id <reviewer> --text <text>
corvid approvals delegate <id> --to-actor-id <other>
corvid approvals batch --approval-ids <id1,id2,...> --tenant-id <tenant> --actor-id <reviewer>
corvid approvals export --tenant <tenant> --since <iso-timestamp>
```

The auth + approval CLI is the operator surface; agent code
interacts with auth + approvals through the existing `approve`
boundary keyword + the runtime's actor / session / tenant context
threading.

## Approvals in agents (the shipped `approve` keyword)

Approve before a dangerous tool fires:

```corvid
effect email_effect:
    cost: $0.05

tool send_email(to: String, body: String) -> Nothing dangerous uses email_effect

agent send(to: String, body: String) -> Nothing uses email_effect:
    approve SendEmail(to, body)
    send_email(to, body)
```

The compiler rejects `send_email(to, body)` without a matching
`approve SendEmail(...)` on the reachable path. The approval flows
into the queue when the agent runs; an operator approves via
`corvid approvals approve <id>`; the agent's run resumes (or
transitions to terminal on deny).

The `await_approval` source keyword that would let the agent pause
and persist its own checkpoint mid-step is post-v1.0 syntax sugar
— today the runtime achieves the same persistence by composing the
existing `approve` keyword with the durable job runner (`corvid
jobs run --queue=...`).

## Tenant isolation

Every actor record carries a `tenant_id`. The approval queue
refuses cross-tenant approve / deny operations (`tenant
mismatch` error). The API key + session stores enforce the same.
Adversarial tests:
`crates/corvid-runtime/src/approval_queue.rs::approval_bypass_rejects_tenant_crossing_actor`
+ `crates/corvid-runtime/src/auth/sessions.rs::session_runtime_rejects_expired_revoked_and_cross_tenant_sessions`
+ `crates/corvid-runtime/src/auth/api_keys.rs::api_key_runtime_rejects_wrong_tenant_revoked_expired_and_user_actors`.

The source-level `tenant Org { ... }` block that would let the
typechecker refuse a cross-tenant value at compile time is post-
v1.0; until then the runtime's reject-at-call-time check is the
guarantee `tenant.cross_tenant_compile_error` row tracks (currently
OutOfScope with reason naming the post-v1.0 slice).

## Audit + replay

Every approval transition writes a trace + audit event the
compliance review consumes. Replay an approval session
deterministically:

```sh
corvid approvals export --tenant <tenant> --since 2026-01-01T00:00:00Z > approvals.jsonl
corvid replay approvals.jsonl
```

## Pointers to the registry contracts

| Property | Registry id | Class | Where |
|---|---|---|---|
| API keys hashed at rest | `auth.api_key_at_rest_hashed` | RuntimeChecked | `crates/corvid-runtime/src/auth/api_keys.rs` |
| JWT kid rotation enforced | `auth.jwt_kid_rotation` | RuntimeChecked | `crates/corvid-runtime/src/jwt_verify/` |
| OAuth PKCE required | `auth.oauth_pkce_required` | RuntimeChecked | `crates/corvid-runtime/src/auth/oauth.rs` |
| Dangerous tool requires approve | `approval.dangerous_call_requires_token` | Static | `crates/corvid-types/src/checker/` |
| Session rotation on privilege change | `auth.session_rotation_on_privilege_change` | OutOfScope | gated on `35V2-P39-D-LR-session-rotation-hook` (launch-readiness) |
| CSRF double-submit | `auth.csrf_double_submit` | RuntimeChecked | `crates/corvid-runtime/src/auth/csrf.rs` |
| Cross-tenant compile error | `tenant.cross_tenant_compile_error` | OutOfScope | gated on `35V2-P39-I-post-v1.0-auth-syntax-sugar` |
| Approval policy clause static check | `approval.policy_clause_static_check` | OutOfScope | gated on `35V2-P39-I` |
| Approval batch equivalence typed | `approval.batch_equivalence_typed` | OutOfScope | gated on `35V2-P39-I` |
| Approval confused-deputy typecheck | `approval.confused_deputy_typecheck` | OutOfScope | gated on `35V2-P39-J-LR-role-coverage-reachability` |
