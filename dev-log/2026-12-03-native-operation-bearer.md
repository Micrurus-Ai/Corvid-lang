# 2026-12-03: Native code sends an operation's own credential, now proven

**Found:** the roadmap listed C4 (user credentials) as refused in native code, for both `auth: bearer(token)` and `by.token(...)`. The first half was already working. Native connector dispatch (N1) builds each request through the runtime's one `build_connector_request`, which turns the operation's `bearer_param` into its `Authorization` header from the revealed `Secret` argument, as on the interpreter. Nothing proved it, so the roadmap could not say so.

**Added:** `corvid_run_native_sends_an_operations_own_bearer_token`. `corvid run --target native` on a program whose operation declares `auth: bearer(token)`, called with a `Secret` from `std:secrets`, stays native. The request carries the person's token and not the connector's own key.

**Remains:** `by.token(...)` reads a `Caller`, and native code refuses a `Caller` parameter (an action's authorization check runs on the interpreter), so it waits on native actions that take one. The roadmap and proposal now say exactly that.
