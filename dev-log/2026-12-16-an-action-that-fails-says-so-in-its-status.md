### An action that fails says so in its status

**Why.** Two AI testers on 0.2.4 found that an action declared `-> Result<T, E>` that returns `Err(...)` is answered `200 OK` with the error as its body (readiness item 162, issue #749). A caller had to read the body to learn the call failed; `fetch`, a retry rule and a monitor all recorded a success.

**What this change does.** A returned error is answered `409` when the action's declared error is a conflict and `422` otherwise. The body is the value the action returned, unchanged. The rule is one function, `corvid_runtime::action_status::of_returned_error`, reading the action's declared return type; `corvid serve` answers with it. A form's page shows the error as before and carries that status, and the page's script reads that page as it reads a success's.

**It changes what a correct program does,** so it follows the [proposal](../docs/proposals/an-action-that-fails-says-so-in-its-status.md) and waits for the owner's approval in writing before it merges. The proposal lists what the change alters in this repository: one test.

**Tested.** The rule's unit tests (13 with the page's); `serve_actions` and `serve_activity` (24), including a new test of the status and the one test that held the old status, updated; the form page's unit tests (3). Before any test was touched, 117 tests that drive an action over HTTP or a form were run against the change to find what held the old status. On Linux.

**Not tested.** Every test of the command and the driver in one run (the disk filled; CI runs them). A conflict from a real table through HTTP: the rule is held by type in a unit test. A browser driving a form whose action returns an error. The generated clients and OpenAPI, which are the next slice.

**Both tiers.** Runs on `corvid serve` and on a built server, with the same status from the same function; the built server's half is in the same pull request (see the dev-log entry of 2026-12-17). The tests that compare the two servers failed when only `corvid serve` had changed, which is how the two halves came to land together. `409` from a built server waits for native code to accept a conflict in an action's return type.
