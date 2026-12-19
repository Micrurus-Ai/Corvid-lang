# A built server can be told to keep nothing

**What.** `CORVID_SERVE_STATE=memory` tells a built server to keep sign-ins, approvals and held requests only while it runs ([proposal](../docs/proposals/a-built-server-can-be-told-to-keep-nothing.md)). It makes a `0700` directory for the run with `create`, so a path made first is refused, and sets `CORVID_SERVE_DATA_DIR` to it before any thread starts, so every runner inherits it. It prints `corvid serve`'s start line, asked of a runner (`CORVID_KEPT_STATE_LINE`), and removes the directory when it stops. Neither, both or another value is refused, naming both.

**Decided with the session that owns `corvid serve`.** My first draft gave a built server with no directory a private one by default. Desktop pointed out that this makes "everything is lost on restart" a default nobody chose, on the deployed artifact, against [No hidden defaults](../AGENTS.md#no-hidden-defaults-for-consequential-policy). I agreed. The proposal records the first draft as a rejected alternative, and the roadmap item, which had read the difference as a gap, was reworded.

**Single source of truth.**
- The start line's words moved from `corvid serve` into `corvid-runtime` (`kept_state_line`, a pure move in its own commit), and both servers print them.
- The settings' names, the one value and the refusal's words are constants in `corvid_runtime::data_dir`, written into the generated server when it is rendered.
- The CSRF secret now follows one rule in every runner (`sign_in::context::deployment_csrf_secret`). Before, the sign-in context fell back to the secret kept in the data directory while the route runner and the approvals endpoint stopped without `CORVID_CSRF_SECRET`. Only the server's start check requiring the secret kept those from disagreeing.

**Made stronger.** A built server never caught SIGTERM or Ctrl-C; it died mid-request. One told to keep nothing now stops gracefully, with ten seconds for requests in flight, since an open event stream would otherwise keep it from stopping. Other built servers stop as before: catching signals only where there is something to clean up keeps their behavior unchanged.

**Tested.**
- `a_built_server_can_be_told_to_keep_nothing.rs`:
  - a signed-in person's answers (a route and an action, with and without a session) compared with `corvid serve`'s;
  - the start line compared with serve's;
  - the directory's `0700` mode;
  - the CSRF token checked with the secret kept for the run;
  - the directory removed on SIGTERM, with a clean exit;
  - the three refusals.
- `a_built_server_is_ready_only_when_its_stores_answer.rs` now also checks the refusal names the second choice.
- Run before the push: the corvid-cli tests of built servers that sign people in or hold approvals, `built_server_live`, and the runtime and driver unit tests.

**Not tested.** Windows, which has no SIGTERM (Ctrl-C is caught there, untried). A crash or SIGKILL leaves the directory behind, readable only by its user; that is in the proposal's "not covered".
