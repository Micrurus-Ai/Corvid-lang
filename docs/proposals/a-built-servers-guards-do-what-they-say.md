# A built server's guards do what they say

Written 2026-12-27, before the code.

## What is wrong

A server built with `corvid build --target=server` reads two settings from its environment that promise protection and give none.

- **`CORVID_REQUIRE_AUTH=1`** answers `401` to a request with no `Authorization: Bearer ` header. It never reads the token. `Authorization: Bearer x` passes, so anyone who knows to send the header is let in, and the operator who set "require auth" believes the server is closed.
- **`CORVID_RATE_LIMIT_REQUESTS=N`** counts every request since the server started. After `N` requests every request is answered `429`, for every caller, until the server is restarted. It limits no rate: it is a server that stops answering.

Neither setting is in the reference, a guide or an example. Each is read only by the built server's template (`crates/corvid-driver/src/build/server_render.rs`) and held by one test that asserts the broken behaviour. `corvid serve` reads neither.

## What already protects a server

A route or an action says who may call it in source: `route POST "/payments" body Payment -> json Receipt requires authenticated:`. Both servers check that from one implementation (`corvid_runtime::route_policy`): the session cookie against the program's session store, the CSRF token on a state-changing request, the person's roles read fresh, and an assistant's bearer token against the grant the person made (`corvid_runtime::delegation_grants`), stored only as a hash. A made-up token is `401`. The compiler sees the policy, the contract publishes it, the page's forms and an assistant's tool list follow it.

## The design

### `CORVID_REQUIRE_AUTH` is removed, and a server started with it refuses to start

Two ways were open.

1. **Make it real**: every request must carry a session or a granted token the server verifies.
2. **Remove it** and refuse to start when it is set, saying what it never did and what does the job.

Removal wins.

- **One obvious way.** `requires` already says who may call each route, in source, where the compiler, the contract, the interface and an assistant all read it. A second switch in the environment that says the same thing more coarsely is a second spelling, and one the compiler cannot see: the contract would publish a route as public that the running server refuses.
- **A whole-server gate cannot be made real without exceptions nobody declared.** A person gets a session by reaching the sign-in routes without one; a load balancer reads `/healthz` without one; a webhook's sender is verified by its signature, not a session. A real gate needs a list of what it leaves open, and that list is a policy. Under "No hidden defaults" a policy with several reasonable values is declared in source, which is what `requires` is.
- **A program served by its entry agent has no sign-in at all** (no `identity` block, no session store), so there is no credential such a server could verify. Making the setting real there would mean inventing one.
- **Both servers alike.** `corvid serve` never had the setting. Removal makes the two agree; making it real would need it built twice or leave them apart.

The refusal, one line in the list a built server already prints for settings it cannot start with:

```text
corvid: this server cannot start until these settings are fixed:
  `CORVID_REQUIRE_AUTH` is set, and no server reads it any more: it only checked that a request had an `Authorization: Bearer` header and never checked the token, so any token was let in. Remove the setting. To let in only a signed-in person or an assistant they granted, write `requires` on the route or action, such as `requires authenticated`
```

It refuses for any value that is not empty, including `0` and `false`: the setting is gone, and a start that ignores `CORVID_REQUIRE_AUTH=yes` (which the old code read as off) is the silent case this change exists to end.

### `CORVID_RATE_LIMIT_REQUESTS` is removed the same way, and the real limit is filed

A rate limit decides who is refused and what a caller costs, so it is an access and cost policy. Its real shape is a count per window, per caller where the caller is known, answered `429` with `Retry-After`, declared in source so the contract can publish it and a generated client can wait, and run by both servers from one implementation in `corvid-runtime`. That is new grammar shared with the interface side (proposed first, one working day's wait) and a store both servers share. It is its own piece of work, filed at the front of the built-server section of the [backend and AI roadmap](../backend-ai-roadmap.md).

What cannot wait is the broken counter. An environment variable with a window nobody declared is not a narrowed rate limit; it is a different thing with the same name. So it is removed now:

```text
  `CORVID_RATE_LIMIT_REQUESTS` is set, and no server reads it any more: it counted every request since the server started and, past that number, answered 429 to every caller until a restart, which is not a rate limit. Remove the setting. Corvid has no rate limit for requests yet; until it has one, limit them at the proxy or load balancer in front of this server
```

### Both servers, one list

The names and sentences live once, in `corvid_runtime::retired_settings`. A built server is not linked against `corvid-runtime`, so its template is rendered with the list (as it is with the data directory's sentences); `corvid serve` calls the same module at start and refuses in the same words; `corvid doctor` marks each one that is set. `corvid serve` never read these settings, but an operator who moves a deployment from a built server to `corvid serve` with `CORVID_REQUIRE_AUTH=1` still in its environment holds the same false belief, and is told the same way.

## Which stability rule applies

[What may change](../stability.md) covers a renamed or removed command or flag: it keeps working with a warning for two releases and six months. That rule is not the one here, for two reasons the page itself gives.

- **"Anything the reference marks 'not yet'" and behaviour outside the reference is not covered.** Neither setting was ever in the reference, a guide, `corvid doctor` or an example.
- **"New refusals. When the compiler starts refusing something that was a mistake all along … that is a fix, not a breaking change. It is listed in the release notes."** A setting that reports protection it does not give is that mistake. Keeping it working with a warning would keep servers running open while their logs say otherwise; a warning in a log is exactly what an operator who believes the server is closed does not read.

A server that started on the last release with either setting is refused on the next, so the change has its own record for the release notes: [`docs/releases/next-a-setting-that-protected-nothing-is-refused.md`](../releases/next-a-setting-that-protected-nothing-is-refused.md). No correct program's answers change: with neither setting set, nothing differs.

## The three tiers

- **Backend.** The policy stays where the backend already checks it: `requires`.
- **Interface.** Nothing new. A page already learns from the contract which actions need a sign-in; an environment gate was invisible to it and would have made a form post to a route the contract called public and the server refused.
- **AI.** An assistant's token is verified against its grant on every call. The removed check let any bearer token past the outer gate, and suggested to an operator that this was the check on assistants. It was not, and now nothing says so.

## Native and interpreter

Refusing to start is the same on both: one list, read by both. The filed rate limit is to be built for both from one implementation.

## Out of scope

- The other settings only a built server reads (`CORVID_HANDLER_TIMEOUT_MS`, `CORVID_MAX_REQUESTS`, `CORVID_HOST`, `CORVID_PORT`, `CORVID_BUILD_ID`, `CORVID_OPS_SIGNING_KEY`, `CORVID_OPS_KEY_ID`): behaviour unchanged here. The handler timeout's undeclared 30 seconds, which `corvid serve` does not have, is filed.
- The rate limit itself.

## Tests

- `corvid_runtime::retired_settings`: a set name is one line; an unset or empty one is none; no line carries the value.
- `build_server`: a built server started with each setting does not start, names the setting, says why, and does not print the value; with neither, it starts. This replaces the assertions that held the broken behaviour.
- `serve_smoke` (or the nearest `corvid serve` start test): `corvid serve` refuses the same way.
- `doctor`: a set retired setting is marked and fails doctor.
