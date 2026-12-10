### A native action checks its `Caller` (native callers NC-4a)

**Why.** An action that takes a `Caller` must hold that caller's roles and permissions against its `requires` on every call (shared actions B10). The interpreter checks this, and native code refused any agent that takes a `Caller` (`CallerNotNative`). A built server's actions need the check natively ([proposal](../docs/proposals/native-callers.md), "Actions in a built server").

**What changed.**
- **One comparison for both tiers.** `route_policy::missing_authority` names the first role or permission a caller lacks, and `route_policy::lacks_authority` words the refusal. The interpreter's B10 check and its error message now call them.
- **The check where an action begins.** An action agent with a `Caller` parameter starts with `corvid_action_check_caller`. It reads the caller through its plan and holds it against the action's `requires`, which codegen embeds per action (`action_policies`). A caller without the authority stops the run with the new `TypedStop::InsufficientAuthority`.
- **A typed stop with serve's answer.** `InsufficientAuthority` gives `403 insufficient_authority` with the sentence serve's mapping gives, and `corvid_driver::public_failure` now builds that answer from the same stop.
- **The refusal is lifted for route runners.** In a built server's route runner, a `Caller` is either a route's `actor`, verified from the session, or an action's, checked on entry, so none is refused there. Other native builds still refuse one, since their host could pass any caller.

**Found and fixed.** A built server ignored a program's actions. It built, and `POST /actions/<name>` answered 404 where `corvid serve` runs the action. The build now refuses a program with actions, naming each action and the slice that serves it (NC-4b), rather than answer differently.

**Proof.**
- `route_policy` unit test: the first missing role, then permission, and the wording.
- The interpreter's action tests pass on the shared check.
- `native_routes`: a program with an action is refused at build, by name.
- The check runs end to end once NC-4b serves actions, with parity tests against `corvid serve` there.
