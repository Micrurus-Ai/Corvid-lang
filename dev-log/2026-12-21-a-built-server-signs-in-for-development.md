# A built server signs in for development

Issue #1007, found by a tester on 0.2.6-beta.1: sign-in and approvals could not be tried on a built server, because it had no development sign-in. Proposal: `docs/proposals/a-built-server-signs-in-for-development.md`.

**What.** `./target/server/main_server --dev-sign-in` serves the development sign-in page `corvid serve --dev-sign-in` serves, with the same rules:

- Only the flag turns it on. The server reads it from its own command line and hands it to its runners through `CORVID_DEV_SIGN_IN_RUN`. It sets that variable when the flag is given and takes it away when the flag is not, so a value left in the environment never turns the page on.
- The server refuses to start with the flag unless `CORVID_HOST` is an address of this computer and `CORVID_PUBLIC_URL`, when set, names this computer. The sentence is `corvid serve`'s.
- The page answers only requests addressed to this computer, by `Host` and `Origin`.
- The people it signs in are kept in `dev-sign-in.sqlite` under the data directory, never in the real store. A provider with no credentials is the page, not a reason to refuse to start.
- The server prints the warning `corvid serve` prints as it starts.

**One implementation.** The page, the refusal, the address checks, the name and tenant rules, the sign-in, the login link that leads to the page and the start-up warning were in `corvid-cli`'s `serve_auth/dev_sign_in.rs`, written against `axum`. A built server's runner could not reach them there. They moved to `corvid_runtime::sign_in::dev` in a commit of their own, with no answer changed, and both servers call them. The choice of which store a server's sessions are in moved to `route_policy::sessions_store_in`, used by the sign-in context and by the runner's session check alike.

**Found while building it.** The first run of the new test had the built server signing people in and `/auth/session` knowing them, while an action said 401. The runner checked a request's session against `auth.sqlite` whatever the server was started with. `sessions_store_in` is that fix.

**Readiness 265, found by a tester on beta.2 and taken here.** A built server took any argument without a word, so `main_server --dev-sign-in` used to start, print "listening", and answer `/auth/dev` with 404. The earlier design in [native callers](../docs/proposals/native-callers.md) said a built server refuses the flag, but nothing did. `main()` now takes `--dev-sign-in` and refuses any other argument with exit 2: "this server does not take `X`; the one argument it takes is `--dev-sign-in`, and everything else is set in its environment". So a mistyped flag is never a server that quietly has no page. That line of native callers now says what happened.

**Changed for both servers.** The page said "It is served only by `corvid serve --dev-sign-in`", which is wrong on a built server. It now says "only by a server started with `--dev-sign-in`". No test held the old sentence.

**Tested.**

- `a_built_server_signs_in_for_development`, with 4 tests, runs the same steps on `corvid serve --dev-sign-in` and on the built server and compares every status and body: the page, the app's own sign-in link, an action with nobody signed in, with an editor and with a viewer, the editor's session, the page from another site, an unknown role, a name that is not plain, and no name. It also checks the refusal on `0.0.0.0` and with a `CORVID_PUBLIC_URL` of another host (`corvid serve`'s sentence on both), the built server's start-up warning, and that the variable left in the environment without the flag still leaves the server refusing to start without the provider's credentials.
- `corvid serve`'s own development sign-in tests pass unchanged: `serve_dev_sign_in`, `dev_sign_in_tenants_and_a_second_person`, `signed_out_browser_goes_to_sign_in` and `a_form_to_a_signed_in_route_carries_its_token`. So do the runtime's library tests, the built-server tests listed in the pull request, and `cargo check --workspace --all-targets`.

**Not tested.**

- No browser was driven. The page is the one `corvid serve` already sends.
- Approval steps decided by a second person on a built server under the flag. They read sessions through the same `session_store`, but no test takes that path.
- A built server with `CORVID_SERVE_STATE=memory` under the flag. Its warning is written to say the people are kept in memory, since the directory goes when the server stops, but no test starts one.

**Still different.** A program with no `identity` block, started with the flag, is refused off this computer by `corvid serve`. A built server only says the flag has nothing to do. Neither serves a page there.

**Filed.** Readiness 264: under `--dev-sign-in`, `/readyz` on both servers checks the real sign-in store, and opening it creates it, not the development store the server signs people in with.
