### A built server signs people in (native callers NC-3b, NC-3c)

**Why.** NC-2 let a built server check a signed-in route, but nobody could sign in through it: its sessions had to come from `corvid serve` against the same store. NC-3a moved the sign-in answers into `corvid_runtime::sign_in::answers`. This slice serves them from the route runner ([proposal](../docs/proposals/native-callers.md)).

**What changed.**

- **An answer with headers from the runner (NC-3b).** A route's answer so far was a body and an exit status. A sign-in answer is a redirect with cookies.
  - Run with `CORVID_SIGN_IN=1`, the runner reads one JSON line from standard input: the route, provider, raw query, `Host` and `Cookie`.
  - It builds the sign-in context exactly as serve does, `AuthContext::from_identity` with the program's `identity` block (now embedded whole in the route table) and the store under `CORVID_SERVE_DATA_DIR`.
  - It answers through the same functions serve's handlers call, and prints the `SignInAnswer` as one JSON envelope, exiting with `SIGN_IN_EXIT`.
  - The wrapper relays only the envelope's status, `Location`, each `Set-Cookie` and its text or JSON body, never a header the runner names freely.
- **The built server serves sign-in (NC-3c).**
  - `/auth/{provider}/login`, `/auth/{provider}/callback`, `/auth/logout` and `/auth/session` are matched before the program's routes, each with the one method serve's router gives it. Another method is a 405.
  - A callback's query is read as any route's query is.
- **Refused at start, by the runtime's own check.** The wrapper runs the runner once with `CORVID_SIGN_IN_CHECK=1`, which builds the sign-in context. A missing `CORVID_OAUTH_<PROVIDER>_CLIENT_ID` or secret stops the server with the runtime's message, rather than failing at the first sign-in. The development sign-in page stays `corvid serve`'s.
- **`run_handler` takes what it runs** (`Run::Entry`, `Run::Route`, `Run::SignIn`), so every run of the handler goes through the one place that reads its pipes, bounds its time and answers early.

**Found and filed.** No test signs a person in end to end through either server against a provider: the callback is tested with a mock identity provider at unit level, which both servers now share. Filed on the roadmap with a local provider stub as the stronger test.

**Three tiers.** Backend: a signed-in application deploys natively, from first sign-in to signed-in routes. Frontend: the app's sign-in links, the session cookie and `/auth/session` behave the same in production. AI: a person signed in to the deployed app can grant an assistant authority over the same sessions.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`:
- `corvid serve` and the built server give the same status and body for:
  - the session signed out and signed in;
  - a callback the provider refused, and one missing its code;
  - an unknown provider;
  - a method a sign-in route does not answer.
- The built server's login redirects to the provider with its callback and a stored state.
- Its logout clears the cookie and revokes the session for both servers.
- It refuses to start without the provider's credentials, naming the variable.
