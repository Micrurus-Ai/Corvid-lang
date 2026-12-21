# A built server signs in for development

*Built 2026-12-21: both slices (#1007).*

Issue #1007. A tester could not try sign-in or approvals on a built server, because a built server has no development sign-in. `corvid serve --dev-sign-in` adds a page at `/auth/dev` where a developer signs in as any name with any declared role. A built program that declares an `identity` block can only be signed in to through a real provider, so its signed-in routes and its approval steps cannot be tried on a developer's own computer.

## The design, in use

```
corvid build main.cor --target=server
./target/server/main_server --dev-sign-in
```

The server starts as it does today and also serves `GET /auth/dev` and `POST /auth/dev`, the same page with the same rules as `corvid serve --dev-sign-in`:

- It is turned on only by the flag. Nothing in the source, the build or the environment turns it on.
- The server refuses to start with the flag unless it listens on this computer only (`CORVID_HOST` is a loopback address) and `CORVID_PUBLIC_URL`, when set, names this computer. The refusal is `corvid serve`'s sentence.
- The page answers only requests addressed to this computer, by `Host` and `Origin`.
- The users and sessions it makes are kept apart from real sign-ins: in a file of their own under `CORVID_SERVE_DATA_DIR` that only a server started with the flag opens, or in memory.
- Without the flag, `/auth/dev` is not served, and a provider with no credentials stops the server at start, as it does today.

## This reverses an earlier decision

[Native callers](native-callers.md) decided that the page stays a `corvid serve` feature, because "a built server is a deployment, and it refuses `--dev-sign-in`". Two things change that. First, a built server is also what a developer tries before deploying, and a tester could not try its sign-in or its approvals at all. Second, the refusal never existed: a built server took any argument without a word, so `--dev-sign-in` started a server that answered `/auth/dev` with 404. The reasons behind the decision still hold, and the design keeps them. The page cannot run where other machines reach it, only a flag on the command turns it on, and what it makes never reaches the real store. With this change a built server also refuses any argument it does not take, naming it.

## Why a flag, and not a setting in the environment

Every other setting of a built server is an environment variable. This one is not, because of what it does: it signs anyone in as any role. An environment variable is inherited. It can sit in a shell profile, a `.env` file or a container's environment and reach a deployed server that nobody meant to start that way. A flag is written on the command that starts this one process. The loopback refusal would stop most such servers anyway, since a deployed server listens on `0.0.0.0`. But a server behind a proxy on the same machine listens on `127.0.0.1`, and that is exactly the case the refusal cannot see. The flag is also `corvid serve`'s own spelling, so there is one way to say it.

**Considered:**

- **`CORVID_DEV_SIGN_IN=1`.** Rejected for the inheritance above.
- **A `corvid build --dev-sign-in` that bakes the page into the binary.** Rejected: a binary built that way can be copied to a server, and the page must not exist in anything that ships.
- **Leaving it to `corvid serve`.** Rejected: the built server is what a developer ships, and its signed-in routes and approvals should be tried as built.

## One implementation

The page, the refusal, the checks on `Host` and `Origin`, the name and tenant rules and the sign-in itself live today in `corvid-cli`'s `serve_auth/dev_sign_in.rs`, written against `axum`. A built server answers sign-in from its runner, through `corvid_runtime::sign_in::answers`, so it cannot call them there. The first slice moves them into `corvid_runtime::sign_in::dev`, written against plain values (a host, an origin, the posted fields) and answering a `SignInAnswer`. `corvid serve` then calls that, with every answer unchanged. The built server calls the same functions from its runner. Nothing is copied.

## What each tier gets

- **Backend.** The built server's signed-in routes, `requires` policies, tenants and approval steps can be tried before a provider is set up, with the session a real sign-in gives.
- **Interface.** The same page, in Corvid's built-in look, keyboard- and screen-reader-usable as the `corvid serve` page is. A signed-out browser sent to sign in is sent to the page, as under `corvid serve`.
- **AI.** Nothing new is exposed. An assistant's grant and an approval reviewed by a second person can be tried on the built program, by signing in under two names.

## Slices

1. Move the development sign-in into `corvid_runtime::sign_in::dev`, with `corvid serve`'s answers unchanged and its tests unchanged. This touches `corvid serve`'s files, so it waits for Desktop's word.
2. A built server takes `--dev-sign-in`. It refuses to start by the same rule, opens the same store, serves the page from its runner, and sends a signed-out browser there. One test runs the same steps on `corvid serve --dev-sign-in` and on the built server: the refusal on a non-loopback address, the page, signing in as two people with different roles, a signed-in route, and an approval decided by the second person. It compares what each server answers.

## Out of scope

- A development sign-in for `corvid run` or a built program that is not a server. Neither serves pages.
- Any change to what `corvid serve --dev-sign-in` answers.

## Stability

This only adds something. A built server started without the flag behaves exactly as it does today, so no rule of [what may change](../stability.md) applies.
