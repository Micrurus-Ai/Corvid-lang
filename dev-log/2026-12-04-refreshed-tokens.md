### A kept sign-in token is renewed when it expires (user credentials C3b)

C3a kept a person's provider token across restarts, sealed under the identity block's key, but only until it expired. Google's access tokens last an hour, so background work acting as a person stopped within the hour.

**Now:** `keep_token: scopes("https://www.googleapis.com/auth/calendar.readonly"), refreshed` keeps the person connected:

- **Sign-in asks for offline access.** Google takes `access_type=offline&prompt=consent`, and Microsoft and generic OIDC take the `offline_access` scope. GitHub, Slack, Discord and Apple return a refresh token under the app's own settings.
- **The refresh token is kept sealed.** It is sealed under the same key, to `<provider>/<person>/refresh`, so it never opens as the access token.
- **An expired read renews once.** When `by.token("google")` finds the access token expired, the runtime renews it at the provider's token endpoint, once for every request waiting on it, and keeps the new pair.
- **Refused and unreachable are kept apart.** If the provider refuses the refresh token (revoked, expired), both tokens are deleted and the read is `None`, so the program offers sign-in again. If the provider can't be reached, the tokens are kept for the next read.
- **Contract and replay.** The contract marks the provider `kept_token_refreshed`, and a replay never contacts the provider.

**Design choices:**
- **One renewal, not one per read.** A lock per person and provider means eight requests that find the same token expired send one refresh. A read that waited finds the renewed token.
- **Several instances.** An instance whose cached token has expired reads the shared store before renewing, since another instance may have renewed already. When a provider that rotates refresh tokens refuses ours, the store is checked once more. If another instance already rotated the token, its new pair is kept, never deleted.
- **The runtime asks; the server knows the provider.** `corvid-runtime` defines a `Renewer` hook, and `corvid serve` sets one that calls the token endpoint through the same gateway sign-in uses, on a blocking thread. `Runtime::caller_token` became async so the read can wait for it.
- **No provider is refused at compile time.** The proposal planned a compile error for a provider that never returns a refresh token. Every supported provider can return one, given its app settings, so none is refused. If a provider returns no refresh token at sign-in, the token is kept until it expires, as before.

**Proof:**
- The runtime tests check:
  - one renewal for eight concurrent reads, with the new pair stored sealed and read after a restart;
  - a refused refresh deletes both tokens, while an outage keeps them;
  - a refusal after another instance renewed keeps that instance's pair;
  - no renewal without a refresh token.
- The sign-in test checks that the refresh token is kept only for a `refreshed` provider and that renewal uses it.
- The provider test checks each provider's offline-access request.
- The contract test checks `kept_token_refreshed`.
- The grammar drift sample and `docs/reference/grammar.md` carry `, refreshed`.
