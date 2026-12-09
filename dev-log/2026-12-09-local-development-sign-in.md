### Local development sign-in: `corvid serve --dev-sign-in` (market readiness, item 5)

**The gap.** `corvid serve` refused any program with an `identity` block until each provider's client id and secret were set. The README's main example, every approval route and every assistant feature needed a Google OAuth application before a first look. Our tests got round it with dummy credentials and a user written straight into the session database.

**What ships** ([proposal](../docs/proposals/local-development-sign-in.md)). With the flag, a provider that has no credentials is replaced by a page at `/auth/dev`: a name, the roles the `identity` block declares as tick boxes, a tenant when the program does not fix one. The app's own `/auth/<provider>/login` link redirects there. A provider with credentials keeps working beside it. Without the flag the refusal stays and now names the flag.

**The session is the real one.** The OAuth callback's session creation and its two cookies were factored into `issue_session` and `signed_in_response` (`serve_auth/routes.rs`), and both ways of signing in call them. So a development session cannot differ from a provider one in a way that hides a bug.

**Found and fixed: a provider sign-in never sent the session cookie.** The callback answered with its two `Set-Cookie` headers as a list of header pairs, and the second pair replaced the first, so the browser received the CSRF cookie and no session cookie. A person who signed in at Google came back signed out. Nothing caught it: the callback's tests call the blocking half directly, and the server tests write a session into the database and send the cookie themselves. The first test of this slice that signed in through the HTTP response failed on it. `signed_in_response` now appends each cookie, and `a_completed_sign_in_sends_the_session_cookie_and_the_csrf_cookie` holds it. Not confirmed against a real provider, which needs credentials; the response is the same function either way.

**Why it cannot reach production.** Each is enforced:

- only the command-line flag turns it on (no environment variable, source or config);
- refuse-to-start unless the listen address is loopback, and when `CORVID_PUBLIC_URL` names another host;
- the page answers only when `Host` is this computer and `Origin`, if sent, is too, which stops another website in the same browser and a DNS name pointed at loopback;
- with the flag the auth store is in memory whatever `CORVID_SERVE_DATA_DIR` says, so a user made on the page cannot be in a store a real run opens;
- the banner warns, the page says what it is, each sign-in is printed.

**Decisions.** The flag over a `provider dev` line in source (that would ship) and over an environment variable (those get copied). In-memory users over durable ones with a mark (every reader would have to honour the mark for ever). Not automatic on loopback when credentials are missing: a server that silently accepts anyone is a hidden default with an access consequence. The page stands in for the invitation as well as the provider, so `first_login: invited` does not block it.

**Three tiers.** Backend: an ordinary signed-in actor. UI: the page is generated from the `identity` block's roles, nothing per app. AI: an assistant can be connected to a local app and confirm actions as the signed-in person.

**Proof.** `crates/corvid-cli/tests/serve_dev_sign_in.rs`, five tests on a real server: the refusal without the flag names it; sign-in with the roles ticked runs a permission-guarded action, a role without the permission and no role are refused, re-signing with fewer roles takes the rest away, the login link redirects, `/auth/session` answers; another site's `Origin`, an undeclared role and a bad name are refused and no `auth.sqlite` is written; the flag is refused on `0.0.0.0` and with a foreign public URL; without the flag the page is 404. Unit tests for the address, host and origin checks in `serve_auth/dev_sign_in.rs`.

**Not checked.** In a browser. An approval reviewed by a second development user and an assistant connection were not run end to end here; both read the same session. `tenant: from_claim` and `from_invitation` forms have no server test. Safari does not keep a `Secure` cookie on `http://localhost`.

**Filed.** The `corvid dev` console's sign-in buttons still point at the provider.
