# Local development sign-in

Market readiness, item 5: the flagship demos need real Google credentials.

## The problem

`corvid serve` refuses a program with an `identity` block until every provider's client id and secret are set:

```
error: main.cor declares an `identity` block whose login surface cannot be served:
missing OAuth client id for provider `google`: set `CORVID_OAUTH_GOOGLE_CLIENT_ID`
```

So the README's main example (`examples/project_board`), every approval route and every assistant feature cannot be tried on a laptop without first registering an OAuth application with Google. Our own tests get round it by setting dummy credentials and writing a user straight into the session database, which is not something to ask of a first-time user.

## What ships

```
corvid serve --dev-sign-in
```

With the flag, a provider that has no credentials is replaced by a local sign-in page at `/auth/dev`:

- the page lists the roles the `identity` block declares; you type a name, tick roles, and are signed in;
- the session is the one a real sign-in gives: the same session record, the same two cookies, built by the same function the OAuth callback uses, so everything downstream (actions, `requires`, approvals, assistants, live updates) behaves as it will in production;
- `/auth/google/login` (or any provider without credentials) redirects to the page, so an app's own "Sign in" link works unchanged;
- signing in again under another name gives a second person, which is what an approval needs (the reviewer may not be the requester);
- a provider whose credentials *are* set keeps working as normal beside it.

Nothing changes in the program's source. The `identity` block stays the production one.

Without the flag, the refusal stays, and its message now ends: "or, to try the app on this computer without a provider, run `corvid serve --dev-sign-in`".

## Why it cannot reach production

The page signs anyone in as any role, so each of these is enforced, not advised:

1. **It is never on by default.** Only the command-line flag turns it on. No environment variable, no source setting, no config file: a deployment cannot inherit it.
2. **It refuses to start unless the server listens on this computer only.** `--dev-sign-in` with a listen address that is not loopback (`127.0.0.1`, `::1`), or with `CORVID_PUBLIC_URL` naming another host, is a refuse-to-start that says why.
3. **The page answers only requests addressed to this computer.** A request whose `Host` is not `localhost`, `127.0.0.1` or `[::1]`, or whose `Origin` is another site, is refused. That stops another website open in the developer's browser, and a DNS name pointed at loopback, from using it.
4. **Nothing it creates is stored.** With the flag, users, roles and sessions are kept in memory, even when `CORVID_SERVE_DATA_DIR` is set. A user made on the page cannot exist in a database that a later, real run opens.
5. **It says so.** The startup banner prints a warning line, the page is headed "Development sign-in", and each sign-in is printed to the terminal.
6. **A built server does not contain it.** `corvid build --target=server` has no sign-in code at all today, so there is nothing to refuse there; the deployment commands do not pass the flag.

## Tenancy and provisioning

The page stands in for the provider *and* for the invitation, since there is nobody to invite a local user.

- `tenant: fixed("x")`: the user is in `x`.
- `tenant: from_claim(...) allow "a", "b"`: the page offers the allowed tenants.
- `tenant: from_invitation`: the page asks for a tenant name, `dev` by default.
- `first_login: invited` does not block the page. The roles ticked are the roles held, replacing any the same name had.

## The three tiers

- **Backend:** routes and actions see an ordinary signed-in actor, with the roles and permissions the `identity` block gives.
- **UI:** the page is generated from the `identity` block, so its roles are always the app's own; nothing is written per app.
- **AI:** an assistant can be connected to the local app and confirm actions as the signed-in person, which before needed a Google project. What an assistant may call is still only what the source declares.

## Alternatives considered

- **A `provider dev` line in the `identity` block.** It puts a sign-anyone-in provider in source that also ships. A flag that is refused off this computer cannot be deployed by mistake.
- **An environment variable (`CORVID_DEV=1`).** Environments are copied between machines and into containers; a flag on a command line a person typed is not.
- **Dummy credentials documented for local use.** The login link would still send the browser to Google and fail there.
- **Writing dev users to the durable store, marked.** Every reader of the store would have to honour the mark for ever. Keeping them in memory needs no rule.
- **Turning it on automatically when credentials are missing on loopback.** A server that silently accepts anyone is a hidden default with an access consequence.

## Not in this slice

- The `corvid dev` console's sign-in buttons still point at the provider.
- `corvid auth grant` and invitations are not visible while the flag is on, because the store is in memory.
- Safari does not keep a `Secure` cookie on `http://localhost`; the same is true of a real provider used locally. Chrome, Edge and Firefox do.
- The page is not in the Application Contract: it is not part of the application.

## Amendment, 2026-12-15: the cookie is not marked `Secure` over plain HTTP

Found on macOS before 0.2.4. The session cookie was marked `Secure` under `--dev-sign-in`, as everywhere else. The page is served over plain HTTP on this computer; Chrome and Firefox return a `Secure` cookie to a loopback address anyway, and Safari does not. In Safari a local user signed in and was sent back to sign in, for ever. The guide told readers to use another browser, which is the wrong answer for the default browser of every Mac.

While the flag is on, the cookie is not marked `Secure`, unless `CORVID_PUBLIC_URL` is an `https` address (a local TLS proxy), where it keeps the mark.

Why this does not weaken anything: the mark tells a browser to send the cookie only over HTTPS, and there is no HTTPS here to send it over. The flag already means the server refuses to start unless it listens on this computer only, the page answers only requests addressed to this computer, and every user and session it makes lives in memory. `HttpOnly` and `SameSite` are untouched.

Alternatives considered: telling Safari users to use another browser (the state before, and a tester who cannot sign in does not come back); serving development over HTTPS with a generated certificate (every browser then shows a warning page, which is worse for a first run); leaving the mark off for any loopback listener (that would change a real deployment behind a local proxy, which the flag does not).

Not done here: a server run without the flag on plain HTTP on this computer, with real provider credentials, still marks the cookie `Secure`, and Safari will not return it. That is a declared posture (`session` in the `identity` block), not a default to change quietly.

### Widened the same day: any server reached over plain HTTP on this computer

The owner asked for the Safari problem to be fixed fully. Tying the rule to the flag left one case: a developer trying an application on this computer with a real provider's credentials, without the flag, met the same loop in Safari.

The rule is now about how the server is reached, not about the flag. The cookie is not marked `Secure` when the server listens on an address of this computer **and** its public address is unset or is an `http` address of this computer. `corvid serve` prints a line saying so when it starts. In every other case the cookie is marked as the `identity` block declares.

- **Decided once, from configuration.** The listen address and `CORVID_PUBLIC_URL`, read at start. Never from a request: behind a proxy a request's `Host` can be anything, and a common proxy default rewrites it to the upstream's own address.
- **A deployment keeps the mark.** A server behind a proxy has its public address set to the `https` one, which sign-in needs anyway for a provider to send a person back. A server that listens on any other address keeps it whatever its public address.
- **Said out loud.** The line at start names what was left off and how to get it back, so the posture is never taken silently.
- **Still the developer's to refuse.** A program whose `identity` block declares `secure: false` already had no mark; one that wants the mark on this computer sets an `https` public address.

What is given up: a server listening on this computer, behind a proxy that terminates TLS, with no public address set, would have its cookie unmarked. Its sign-in with a provider would already be failing for the same missing setting, and the line at start says what to set.
