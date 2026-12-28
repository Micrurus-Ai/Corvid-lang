# A provider's sign-in needs the server's public address (readiness 438)

**What changed.** A server whose provider sign-in can run refuses to start without a sound `CORVID_PUBLIC_URL`, on both servers. "Can run" means that provider's credentials are set, with or without `--dev-sign-in`. The `redirect_uri` a provider is given comes only from that address. Before, without one, both servers built it from the request's `Host` header.

**Why.** Desktop raised this while reviewing 669 (#1473). A built server listens on `127.0.0.1` by default and is often deployed behind a proxy on the same machine. With no public address, that looked like plain HTTP on this computer, so 669's rule would have dropped the cookie's `Secure` mark in production. Checking whether a public address was enforced turned up the larger fault: a provider was asked to send a person's sign-in code to whatever host the request named. That breaks AGENTS.md's rule that a consequential value never comes from a signal the caller controls.

**Decisions.**
- The trigger is a provider whose sign-in can run, not one that is declared. Every starter declares `provider google` and runs with `--dev-sign-in` and no credentials, and those start as before. The check reads `AuthContext::providers`, the same map that makes `/auth/<provider>/login` go to the provider.
- `https://` with a host is accepted anywhere. `http://` is accepted only for this computer (`dev::is_this_computer`), since a `Secure` cookie can never work over plain HTTP elsewhere. Anything else is refused, with what to write. The value is checked whenever one is given, also with no live provider, because the same-origin checks read it.
- One function, `corvid_runtime::sign_in::public_address::refusal`, is called by `corvid serve` after it builds its sign-in context and by a built server's runner in its start check. On a built server the refusal is one line starting with the setting's name, so it is listed with the other settings the server lacks.
- The line to paste names the port the server was told to listen on, or `PORT` when that is `0`.
- `callback_redirect_uri` returns `None` without an address, and sign-in then answers 500 naming the setting. The start check means a running server never reaches that.
- `corvid deploy` lists `CORVID_PUBLIC_URL` beside a provider's credentials (`VariableReader::PublicAddress`).
- Stability: a new refusal of something unsafe all along. Recorded in `docs/releases/next-a-provider-sign-in-needs-the-servers-public-address.md`. Desktop approved the change to what `corvid serve` answers.

**Every other use of a request's `Host`.** `browser_answers::own_origin` and `back_path` (a form's way back and the page to return to after sign-in), `live_socket::same_origin` and `dev::addressed_here` use it only to compare it with another header, and they return a path, never an address. None builds an address from it, so none was changed. `corvid doctor` checks no sign-in provider settings, so it was not changed.

**Tested.**
- New `a_provider_sign_in_needs_the_servers_public_address` (5 tests, each running both servers):
  - with no address, both refuse alike, naming the real port;
  - plain HTTP to another host is refused alike;
  - behind https, a forged `Host` and `X-Forwarded-Host` get the same `redirect_uri` as an honest request, the cookie is `Secure`, and no note is printed;
  - at `http://127.0.0.1:4100`, the cookie is unmarked, the note is printed, and a forged `Host` changes nothing;
  - `--dev-sign-in` alone starts with no address.
- Unit tests for the rule in `public_address.rs` (4). Runtime `sign_in` 51.
- 57 test files that start a server with provider credentials now set `CORVID_PUBLIC_URL=http://127.0.0.1`. That is still plain HTTP on this computer, so their cookies are as before. `native_routes`' check of the `redirect_uri` now expects that address in place of the `Host` the test sent. The full list of what ran is in the PR.

**Not tested.** A real provider round trip, since no session holds real credentials.
