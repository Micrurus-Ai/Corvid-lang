# Calling a service as the signed-in user (limits plan row 7)

**Status:** C1 built 2026-11-26; C2 built 2026-11-27 after frontend review. C1 is connector grammar, which only backend code writes ([HTTP client decision 1](http-client.md#decisions)). C2 adds an item to the `identity` block, so it was posted for frontend review under the propose-then-build law first.
**Owner:** backend (Claude Code).
**Roadmap:** [limits plan](removing-limits.md) row 7; [HTTP client decision 4](http-client.md#decisions).

## The problem

A connector has one credential, the application's own: `auth: bearer(secret("GITHUB_TOKEN"))`. Many real applications call a service as the person using them: list *my* repositories, read *my* calendar, file an issue *as me*. In Python or TypeScript that is a token from the OAuth sign-in, kept somewhere and passed to the client on each call. In Corvid today it cannot be done:
- a connector operation's signature holds no `Secret`, by B04's rule;
- a `header` line cannot carry one, because a `Secret` cannot be joined with text;
- sign-in reads the provider's access token once, to fetch the user's profile, and then drops it.

## The design, in a realistic program

```corvid
identity users:
    provider github:
        keep_token: scopes("repo")
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        member: "issues.file"

connector github_api:
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_APP_TOKEN"))
    timeout: 10s
    redirects: never
    modes: [mock, replay, real]

    operation create_issue(token: Secret, repo: String, issue: NewIssue) -> Result<Issue, IssueError>:
        POST "/repos/{repo}/issues" body issue
        auth: bearer(token)
        on status 401 -> SignInAgain
        on failure -> Unavailable

type IssueError:
    SignInAgain
    Unavailable(reason: String)

action file_issue(repo: String, title: String, by: Caller) -> Result<Issue, IssueError> requires permission("issues.file"):
    assistants: confirm "File an issue in {repo}?"
    return match by.token("github"):
        Some(token) -> github_api.create_issue(token, repo, NewIssue(title))
        None -> Err(SignInAgain)
```

### C1. An operation's own credential

- `auth: bearer(token)` on an operation names one of its parameters. The parameter must be a `Secret`, and that is the only place an operation may hold a `Secret`; the B04 rule stays for every other parameter. The checker names the parameter and the rule when either is broken.
- The operation's `auth:` replaces the connector's for that call. A connector with no `auth:` of its own may still declare operations that have one.
- The token is sent as `Authorization: Bearer <token>` and reaches nothing else. The trace records the argument as `<redacted>`, as every `Secret` argument already is. Replay matches the call without the token, so a recorded run replays without anyone's credential.
- The existing credential rules hold for it unchanged: a redirect to another origin never carries it, and it is never in an `HttpExchange` record.
- It is refused on an `async:` operation. A protocol's arguments are persisted so it can be polled later, and a person's token must never be stored that way.
- `basic(...)` and `header(...)` take parameters the same way when an example needs them; C1 ships `bearer`, the form these tokens use.

### C2. Keeping the user's provider token

- `keep_token: scopes("repo", ...)` on a provider asks for those scopes at sign-in and keeps the access token the provider returns. Without the item, sign-in keeps nothing, as today. Not keeping a token exposes nothing, so leaving the item out is safe, and the program never holds a token it did not ask for. Keeping one is the consequential choice, and it is written in source.
- `by.token("github")`, on a `Caller`, is an `Option<Secret>`. The checker refuses a provider that is not declared with `keep_token:`, naming the item to add. The value is `None` when the token has expired, the person signed in before the item existed, or the session was started by another means, so the program decides what to show. It never fails at run time.
- **Narrowed for now:** the token is held only in memory, beside the session that signed in. A restart, or a request served by another instance, sees `None` until the person signs in again. Keeping tokens across restarts needs encryption at rest, which waits on the key-storage design (Ed25519 and encryption, in the plan's planned work). Refresh tokens wait on the same design. The reference page says so, and the roadmap holds the widening.
- A delegated assistant (B11) reaches the token only through an action the source declares with `assistants:`, and the trace marks each call made with a person's token, so people see which calls an agent made as them.
- **Replay (decided when building, 2026-11-27).** `by.token(...)` is not a pure built-in method: it reads a person's credential, which a replay does not have. Each read is recorded like a tool call (`caller:token`, with the provider as its argument), and its result records only whether a token was present, never the token. A replay serves that record: a present token becomes a placeholder `Secret`, so the run takes the same branches. Any call that would use the placeholder is itself served from the trace, so it never reaches a provider.

### C3. Keeping tokens across restarts, and refreshing them (proposed 2026-12-03)

Encryption at rest K2 to K4 now seal values to their place under a declared, rotatable key, so the reason for C2's memory-only narrowing is gone.

```corvid
identity app:
    encryption: key(secret("IDENTITY_DATA_KEY"))
    provider google:
        keep_token: scopes("https://www.googleapis.com/auth/calendar.readonly"), refreshed
    provider github:
        keep_token: scopes("repo")
    session:
        lifetime: 12h
    provisioning:
        first_login: invited
        tenant: fixed("acme")
```

- **The key, said once, as a database says it.** `encryption: key(secret("NAME"))` in the `identity` block, with `previous: secret("OLD")` while rotating, exactly as in a `database` block. One form for every sealed value in the language. A block that declares `keep_token:` on any provider must declare it: kept tokens are now stored, and where a credential is stored at rest is a decision the source states. Leaving it out is a compile error naming the line to add (no hidden default, and no silent fallback to memory).
- **Stored sealed.** Each kept token is stored in the server's auth store beside the person's sessions, sealed to `<provider>/<person>`. A restart, or another instance sharing the store, reads the same token. Signing out of every session, or revoking the person, deletes their tokens. `corvid serve` reads the key at start and refuses to start without it, as for a database's key.
- **`refreshed`: renewed when it expires.** With `refreshed`, sign-in asks the provider for offline access (each provider's own form of it: Google's `access_type=offline`, Microsoft's `offline_access` scope) and keeps the refresh token too, sealed the same way. When `by.token("google")` finds the access token expired, it renews it once, for every request waiting on it, and stores the new pair. If the provider refuses the refresh (revoked, expired), both tokens are deleted and the read is `None`, so the program offers sign-in again as it does today. Without `refreshed`, the token is kept until it expires and then reads `None`. Asking for offline access changes what the person is asked to consent to and keeps a long-lived credential, so it is written in source, never assumed.
- **Replay unchanged.** `by.token(...)` is still recorded as `caller:token` with presence only. A refresh happens inside that read, so a replay serves the recorded presence and never contacts the provider.
- **Narrowing.** GitHub OAuth apps issue tokens that never expire unless the app turns on expiring tokens, so `refreshed` on `github` is accepted and refreshes only when GitHub sends a refresh token. A provider that never returns one makes `refreshed` a compile error, naming the provider.

#### Across the tiers

- **Backend:** a person connects a calendar once and background work, durable runs and scheduled jobs keep acting as them across restarts and deploys, within the scopes the source declares.
- **Frontend:** nothing new in the contract. The sign-in button already asks for the declared scopes; a `refreshed` provider's consent screen asks for offline access, which the provider shows. `kept_token_scopes` gains `refreshed: true` so a settings page can say "Corvid keeps you connected to Google".
- **AI:** an assistant acting for a person still reaches the token only through declared actions. A refresh is invisible to it, and it never sees either token.

#### Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep memory-only when no key is declared | A silent difference in where credentials live, chosen by omission. |
| A key per provider | More secrets to store and rotate for no gain; the sealing context already separates providers and people. |
| Refresh by default | Asks every person for offline access without the author choosing it. |
| `keep_token: scopes(...)` with a separate `refresh: true` line | Two lines for one decision about one token. `, refreshed` reads as part of keeping it. |
| A table the program declares for tokens | Puts credentials in the program's own data, readable by its queries and agents. The auth store keeps them out of reach of every query. |

#### Questions for frontend development

1. `encryption: key(secret("NAME"))`, with the optional `, previous: secret("OLD")`, as an `identity` item: the same form the parser already reads in a `database` block. Safe for your parser?
2. `, refreshed` after `keep_token: scopes(...)`. Safe for your parser?
3. `kept_token_scopes` entries gain `refreshed: bool`. Acceptable in the contract?

#### Slices

- [x] C3a (encryption at rest K5), built 2026-12-04 after a working day without objection. The identity `encryption:` item (the database's parser, unchanged), required with `keep_token:` (`E0732`); `corvid serve` reads its key, and its `previous:` while rotating, at start (`Runtime::identity_keyring`) and, with a data directory, keeps each token in `kept_tokens.sqlite`, sealed to `<provider>/<person>` (`KeptTokenStore`), so a restart or another instance sharing the directory reads it. Signing out of a person's last session deletes their tokens (`SessionAuthRuntime::has_live_session`). As built, the store is its own file beside `auth.sqlite`, not a table inside it, and there is no separate "revoke a person" operation yet, so sign-out is where tokens are deleted; a server without a data directory keeps them in memory, as it keeps its sessions. Tests: `a_stored_token_survives_a_restart_and_only_its_person_reads_it` and `keeping_a_token_needs_the_key_it_is_stored_under`.
- [x] C3b, built 2026-12-04 after a working day without objection. `, refreshed` after `keep_token: scopes(...)`. Sign-in asks for offline access per provider: Google's `access_type=offline` with `prompt=consent` (Google returns a refresh token on every sign-in only when consent is asked again), and the `offline_access` scope for Microsoft and generic OIDC. GitHub, Slack, Discord and Apple return one under the app's own settings, so no provider is refused; one that returns none simply keeps the token until it expires. The refresh token is kept sealed to `<provider>/<person>/refresh` (`KeptTokenStore` gains a column on open). An expired read renews once per person and provider (a lock per pair, and a read that waited finds the renewed token), through a renewer `corvid serve` sets on its runtime (`serve_auth::token_renewer`, the gateway's `grant_type=refresh_token` call on a blocking thread). The new pair is kept, and a rotated refresh token replaces the old. A 400 or 401, or GitHub's 200 with `error`, is a refusal: both tokens are deleted, unless another instance already renewed with a rotated refresh token, whose pair is kept. An unreachable provider keeps them. The contract's provider gains `kept_token_refreshed` (a sibling of `kept_token_scopes`, since that list holds names). `Runtime::caller_token` is now async. Tests: `an_expired_token_is_renewed_once_and_the_new_pair_is_kept`, `a_refused_refresh_deletes_the_tokens_and_an_outage_keeps_them`, `a_refusal_after_another_instance_renewed_keeps_its_tokens`, `a_token_without_a_refresh_token_is_never_renewed`, `a_refreshed_token_asks_each_provider_for_offline_access`, `a_kept_providers_token_is_kept_for_the_person_and_no_other`, `a_refreshed_token_is_published_as_renewed`.

## Three tiers

- **Backend:** the compiler knows which operations act as a person, and the contract can say so per action.
- **Frontend:** an action whose result is `Err(SignInAgain)` gives the UI a typed reason to offer "Sign in with GitHub again", with the scopes from the declaration, instead of a generic error.
- **AI:** an assistant acting for a person uses that person's token only through declared actions, with the confirmation and trace those already have. Nothing about the token is exposed to it: it never sees the value, only the result.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| A `Secret` `header` line | Decided against in B05 slice 3b: it cannot build `Bearer <token>`, and `Authorization` belongs to `auth:`. |
| A connector-level `auth: bearer(caller)` | Hides where the token comes from and ties a connector to one identity provider. A parameter keeps the source explicit and lets a program pass a token from anywhere. |
| Keeping tokens by default | Would silently store every person's credential. The item makes it a declared choice. |
| `by.token(github)` with a bare name | A new kind of name for one call. A string the checker verifies against the `identity` block reads as plainly and catches the same typo. |
| Storing tokens in a table now | No encrypted column exists, and a plain one would put credentials at rest. Refused until encryption lands. |

## Slices

- [x] C1. Operation `auth: bearer(param)` on the interpreter: parser, checker (a `Secret` parameter, only in `auth:`, refused on `async:`), the runtime sending the revealed token, `<redacted>` recording and replay without the token, and tests for each refusal, for a cross-origin redirect, and that the token reaches no trace or log. Built 2026-11-26. The token is marked as the request's credential header, which the existing redirect handling drops on another origin. The test asserts the marking rather than adding a second redirect test.
- [x] C2. `keep_token: scopes(...)` and `Caller.token("provider")`, with the token held in memory beside its session. Frontend review cleared 2026-11-27. Built 2026-11-27. The parser takes the provider block, the checker refuses an unkept provider (E0717), and the contract lists `kept_token_scopes`. Sign-in asks for the scopes and keeps the token with its expiry, keyed by person and provider. The interpreter reads it as `Option<Secret>` and records each read as `caller:token` with presence only. Tests: `crates/corvid-driver/tests/user_credentials.rs`, the callback test `a_kept_providers_token_is_kept_for_the_person_and_no_other`, and `caller_tokens` unit tests.
- [ ] C3. Durable, encrypted token storage and refresh. This widens C2's memory-only narrowing. Designed 2026-12-03 ([C3 above](#c3-keeping-tokens-across-restarts-and-refreshing-them-proposed-2026-12-03)) as C3a and C3b, sent to frontend development.
- [ ] C4. Native code, with the native connector dispatch: `auth: bearer(...)` and `by.token(...)`. `auth: bearer(token)` runs natively, confirmed 2026-12-03 by a native test (the native dispatch builds requests through the same `build_connector_request`). Native code refuses `by.token` by name today, because it needs a native `Caller`.

## Non-scope

- Acting as a person with a service that is not their sign-in provider (an API key the person pastes). C1 already takes a token from anywhere; storing pasted keys needs the same encryption as C3.
- Token exchange and on-behalf-of flows between services.
