# Typed actions on the live connection

A person editing a live board can submit a declared action through the connection
already delivering its rows. The Corvid form still names the action and the
generated TypeScript client still calls the same method, for example
`await api.rename(7, "Review")`. Apps without an open same-origin connection
continue to POST to the declared action endpoint. Streaming actions keep their
stream transport. This feature adds no grammar.

The client negotiates `corvid.live.v2` or the subscription-only `corvid.live.v1`.
A v2 action call carries a strictly increasing positive call number, the declared
action name, a JSON input or URL-encoded form, and the current CSRF token. A
connection accepts each call number at most once. The result carries the same
call number, status, content, and public run identifier as the HTTP action.
The server chooses the endpoint and caller from its catalog and authenticated
session. The frame cannot supply a principal, permission, URL, or headers.
Both transports enforce the action's current policy at call time and share
input decoding, approval handling, execution, tracing, and reply encoding.
A call that loses its reply has an unknown outcome. The client surfaces this
explicitly and never automatically resends it over either transport. Reading
a fresh snapshot can help the person determine what happened.

The UI benefits from the existing connection and keeps the same receipts.
Assistants with a delegated grant continue to use the B11-authorized action
path. Clients with custom authorization headers or their own fetch handler keep
their requested transport. Global mutation replay, multiplexed action streams,
and a new assistant discovery mechanism are outside this slice.

Each v2 client may have 32 outstanding calls. The server returns status 429
when all slots are occupied. An action input or reply may occupy up to 2 MiB,
and incoming WebSocket envelopes are limited to 4 MiB before JSON decoding.
An undeliverable reply leaves the outcome unknown.
