### The auth guide says what a route accepts

**Why.** The launch plan's floor is that everything a visitor can reach works as written or says plainly that it is not built. The auth guide showed how to issue, rotate and revoke an API key and stopped. A tester issued one, sent it to a route in three different headers and got `401` each time. The readiness list filed this as a missing page. Writing the issue up for contributors (#622) found it is more than that: a served route takes no API key at all. The key store's `resolve_api_key` has no caller in `corvid serve`.

**What this change does.**
- Beside the `corvid auth keys` commands, the guide says a served route does not take a key yet, so nobody issues one expecting to call a route with it.
- A new section, "What a served route accepts": a signed-in session (the `corvid_session` cookie, and the CSRF token for a request that changes something, with the header and cookie names), or a bearer token an assistant was granted with `POST /__delegations`. And that nothing else is accepted.
- A test sends a key as `X-API-Key`, as `Authorization: ApiKey` and as basic authentication, and a bearer token that names no grant, and is refused `401` each time. When a route does take a key, the test fails and the guide is rewritten with it.

**Decisions.**
- Say it is not built; do not build it here. A route a service calls with a key needs choices that belong in source: which routes take one, and what a key may do. That is a proposal, and it is not in the launch. Readiness item 95 stays open for it.
- The commands stay documented. The store works and is tested; what was untrue was the reader's natural conclusion, not any sentence on the page.

**Using all three tiers.** The section is the one place that says how each kind of caller reaches the same action: a person's browser, a program holding a session, and an assistant with a grant.

**Tested.** The new test with the three already in its file (4 of 4), against a real server; the test that compiles every example in the guides.

**Not tested.** The `curl` example in the guide was written from the code and the existing tests, not run by hand with a real session cookie.
