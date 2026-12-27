# The certificate-authority test server says what it saw only once it has recorded it

2026-12-27. A test fix; no change to Corvid itself.

## What was wrong

`a_company_model_gateway_is_refused_when_its_authority_is_not_declared` failed on `main` (run 52080828950, at 6ab945b) with "interpreter: no request crossed: []". The program had refused the certificate and said the right sentence. The test's own server had not yet written down what it saw.

The server in `crates/corvid-cli/tests/company_authority/mod.rs` answers each connection on its own thread and records the outcome when that thread finishes. A client that refuses a certificate closes the connection and exits; the server's thread notices the handshake ended a moment later. `Server::take` returned whatever was recorded at the instant it was asked, so on a loaded runner it returned nothing.

## What changed

`take` now waits until every connection made before the call has been answered and recorded. It makes a connection of its own and closes it; connections are accepted in the order they arrive, so once that one has arrived every earlier one has been counted, and then it waits for none to be open. It gives up after a minute with a message that says how many are still open.

## Tested

- `the_test_server_says_what_it_saw_only_once_it_has_recorded_it` opens a tunnel, asks at once what the server saw, and closes the tunnel 400 ms later. Against the old helper it failed with `left: []`, `right: [HandshakeRefused]`; with the change it passes (1 passed, 0.41 s).

## Not tested here

- The other tests in the two files that use this server (`model_providers_and_mcp_servers_trust_the_declared_authority`, `a_program_trusts_its_companys_certificate_authority`) run a built program too, and on this machine their native half failed to link against a shared build folder holding another worktree's library. They were not run with the change here; CI runs them.
- Windows and macOS.
