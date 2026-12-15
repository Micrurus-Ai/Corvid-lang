### A built server serves actions, and records each call for its person

**What it does.** `corvid build --target=server` now builds a program with actions. The server answers `POST /actions/<name>` as `corvid serve` does: the action's `requires` first, then the input decoded by the rule the contract publishes, then the call recorded for its person and the `action` event, then the body. A signed-in person's call is written to `activity.sqlite` beside the sessions, and read back at `GET /__activity` and `GET /__activity/<id>`. Issue #656.

**How.**
- The runner's table lists each action after the routes, with how its input is read (`RunnerAction`), and the server treats it as a route at `POST /actions/<name>`.
- `ffi_bridge/action_endpoint_exports.rs` is the endpoint in the runner: it reads the call, decodes each parameter through its type's plan (`corvid_action_input`), admits and records the call (`corvid_action_begin`), and ends the record with the answer (`corvid_action_answered`) or with the stop (`call_stopped`, from the one place a run stops).
- The feed is answered from `corvid_runtime::activity_feed`, the answers `corvid serve` gives, through the same answer envelope sign-in uses.
- The words of a refused input are one copy, `corvid_public_json::action_input_refusals`, which serve's `action_calls.rs` and `actions.rs` now call.

**Decisions.**
- *Refuse per call what serve does and a built server does not.* A grant's bearer token, `Prefer: respond-async` and a browser's form that wants a page are each `501` with their own code before the action runs. Answering a grant `401`, or a form with JSON, would be a different answer under the same request.
- *A reversible action is not refused at build.* Native code refuses table operations, so a compiled action changes no row and offers no undo, which is what serve records for an action that wrote nothing.
- *The server ends the record of a run it stopped.* The runner names its entry on standard error (`corvid-activity: <id>`); when the run passes the handler timeout or ends without answering, the server runs the runner once more to end that entry, only while it is pending (`ActivityStore::end_if_pending`).

**Found and fixed.**
- **The compiled caller check never ran.** It found the caller parameter by its type, but a pass before lowering gives a `Caller` a record of its own. No build could reach it until now. Which parameters are callers is read from the program as checked (`route_parameter_record::caller_parameters`). Own commit; held by the test where an action called by another refuses a caller without its permission, on both servers.
- **Codegen still refused a `Caller` in an action for a route runner**, after the driver stopped. It now refuses it for every other product only.

**Narrowings, each refused by name and listed in [native callers](../docs/proposals/native-callers.md):** assistants' grants, run receipts, `retries answered for:`, an action behind approval, an action that answers a stream, a durable action (decided by the contract, as for serve), a page in answer to a form, undo, `/mcp`.

**Three tiers.** One action definition now serves a deployed binary's JSON and form callers with the same validation and permission as the interface's forms under serve, and the person's record of it is the same store the interface's history panel reads. The assistant's side (grants) is the next step.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`, each running one program under both servers:
- 26 calls to seven actions, the same status and body from both, and each admitted call recorded alike by both;
- the feed's list, one entry, another person's entry, no sign-in, `limit`, the same from both, sent `private, no-store`;
- a budget stop and a `try ... timeout` stop, the same answer and record from both; a run stopped by the server's timeout recorded as failed with the sentence its caller got;
- a program with no `identity`: open actions run, the feed is `401`, on both;
- the three `501` refusals, with nothing run;
- an action that answers a stream, a durable action, and `retries answered for:`, refused at build by name.
