### The sign-in decisions move into the runtime (native callers NC-3a)

**Why.** A built server will sign people in through its route runner, which links `corvid-runtime` but not `corvid-cli` ([native callers](../docs/proposals/native-callers.md), NC-3). `corvid serve`'s `serve_auth` mixed the decisions a sign-in makes with serve's axum routes.

**What changed.** These are refactor commits with no change in behavior: one per module, each moved unchanged into `corvid_runtime::sign_in`, with `serve_auth` re-exporting it so every path reading it is unchanged.
- `pkce`: the per-login PKCE, state and nonce material.
- `provider`: resolving a declared provider to its endpoints, verification and credentials.
- `identity`: turning a code exchange into a verified external identity.
- `net`: the reqwest provider gateway.
- `context`: `AuthContext`, the configuration built from the `identity` block. `DevSignIn`, the plain set of providers the development page stands in for, moves beside it; the page itself stays in `serve_auth`, since a built server refuses `--dev-sign-in`.

Paths into the runtime became `crate::` paths, and re-exports nothing reads any more were dropped.

**The routes' answers.** `serve_auth::routes` held the login, callback, logout and session handlers, written against axum. Their decisions moved to `corvid_runtime::sign_in::answers`, as functions over a request's plain parts (provider, query, `Host`, `Cookie`) that give a `SignInAnswer`: a status, a `Location`, each `Set-Cookie` in order, and a text or JSON body.
- Serve's handlers are now adapters. Each turns an answer into exactly the response it gave before: a bare status, plain text or JSON, with its headers.
- The routes' twelve tests moved with the code and assert on answers.
- `renewal`, which reads the moved context and gateway, moved after it.

**Proof.** No behavior changed. The moved modules' unit tests pass in `corvid-runtime` (32), and `corvid serve`'s auth and route tests pass unchanged, with the whole `corvid-cli` suite.
