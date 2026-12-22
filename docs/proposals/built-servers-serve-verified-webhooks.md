# Built servers serve verified webhooks

A route declared `verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes)` is a provider's signed call. `corvid serve` checks the signature over the exact bytes that arrived, before decoding the body or running the handler, and answers `401` to a delivery that fails. A built server (`corvid build --target server`) refuses such a program: "a `verified` webhook runs under `corvid serve` only for now". So an application that takes payments or GitHub events cannot ship as a built server.

## The program

```corvid
type Event:
    id: String
    type: String

server billing:
    route POST "/webhooks/stripe" body Event verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json String:
        return "received " + body.id
```

Both servers must give the same answers:
- a good delivery runs the handler;
- a bad signature answers `401 webhook_signature_invalid`;
- a delivery outside its window answers `401 webhook_expired`;
- a server whose secret is not set refuses to start, naming the secret.

## The design

- **One check.** The part of serve's check that does not depend on axum moves to `corvid_runtime::webhook_route`. That part loads the scheme, secret and window at start, verifies one delivery, and records `webhook.verified` or `webhook.refused`. Serve keeps only the conversion from its `HeaderMap` and the axum `401`. The verifier itself stays `corvid-connector-runtime`'s `verify_webhook`, which `corvid connectors verify-webhook` also calls.
- **Where a built server checks.** The check runs in the route runner, the native program the server's wrapper starts for each request. The runner already links the runtime, reads the body on standard input, and records the run's trace. The wrapper adds the signature headers the scheme reads, as `CORVID_ROUTE_HEADERS`, a JSON object. It does not add every header: the runner needs only these, and nothing else should reach the environment. The runner verifies the body before decoding it. A refused delivery prints serve's body and exits with `UNAUTHENTICATED_EXIT`, which the wrapper already answers `401`.
- **At start.** The server's check at start runs the runner once, and that run also loads every verified route's secret. So a missing secret, or one that cannot key its scheme, refuses to start with serve's sentence.
- **The table.** Codegen's runner table carries each verified route's scheme, secret name and window, read from the IR's `IrWebhookVerification`.

## Alternatives

- **Verify in the wrapper.** The wrapper is generated Rust that links no Corvid crate. It would need a copy of the verifier and of `corvid-crypto`'s HMAC, bytes and secret types: a second implementation of a signature check, the kind of copy that drifts. Rejected.
- **Pass every header to the runner.** This is simpler, but it puts cookies and authorization headers in a child's environment for no reason. Rejected.

## Three tiers

The backend gains a built server that can take a provider's calls. The interface is unchanged. An assistant sees nothing new: a webhook route is not an action, and nothing is exposed to an AI by this.

## Out of scope

A library build of a verified route keeps its refusal (`VerifiedRouteNotNative`), because its host hands requests to handlers with no signature check.

A verified route that takes a `Bytes` body (GitHub's, for example) is refused with every `Bytes` body a built server cannot read yet.

What each server's traces record about a delivery is not yet the same: `corvid serve` records no `webhook.verified` or `webhook.refused` event in any trace, and a built server records a refused delivery as a run. This is market readiness 280, to be decided once for both servers.
