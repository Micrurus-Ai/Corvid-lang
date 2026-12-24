# An untrusted MCP call is an approval step

Readiness items 343 (found with #1244) and 367 (found with #1261). Design: [an untrusted MCP call is an approval step](../docs/proposals/an-untrusted-mcp-call-is-an-approval-step.md).

**What.**

- **One reading of `trust`.** `McpServerEntry::is_autonomous` and `McpConfig::asks_approval` in `corvid-types/src/config.rs` decide whether a server's calls ask a person. `corvid_runtime::mcp::servers_from_config` now calls `is_autonomous`, so the runtime and the checker read the table one way. The checker cannot call `servers_from_config` itself (`corvid-runtime` depends on `corvid-types`), so the decision moved down to where both can call it. `MCP_CALL_TOOL`, `mcp_approval_label` and `confidence_gate_approval_label` moved there too; the runtime's `is_mcp_call_tool`, `approve_mcp_call` and the interpreter's confidence gate use them.
- **How the checker gets `corvid.toml`.** The driver already passes the `CorvidConfig` it loads with `load_corvid_config_for(source_path)` (the same loader `load_mcp_servers` uses) to `typecheck_with_*`. The checker now keeps `config.mcp`.
- **`checker/runtime_approvals.rs` (new).** The approval the runtime asks for at one call: `mcp_call` with a literal server that asks approval, and a tool whose effect is `trust: autonomous_if_confident(T)` (its registry test, `confidence_gated_effect`, is now shared with the effect analysis). A store write under an approval policy is not counted: no Corvid source reaches one today.
- **`checker/approval_steps.rs`.** The walk now follows calls into imported modules (`effects::imported_callee`, shared with the effect analysis), since `corvid add mcp` wrappers live in one, and adds a step for each call the runtime asks about. An `approve` in another module is still not counted, as before (`block_reaches_approval` does not follow modules either).
- **`check_approval_clause`.** A step the runtime asks for makes a declared `@approval` valid (no E0108) and asks for a signed-in caller, as an `approve` does. It counts in W0102. An entry point without `@approval` that can reach an untrusted MCP call is warned, **W0103**, on `STOPS_COMPILING`.

**Decisions.**

- A warning, not an error, for the missing `@approval`: the program compiled before (`docs/stability.md`). Release note in `docs/releases/next-an-untrusted-mcp-call-is-an-approval-step.md`.
- No warning for a confidence-gated tool without `@approval`: below its gate the runtime asks the terminal or a host's approver, which is unchanged.
- No warning for a server `corvid.toml` does not declare, or with no `corvid.toml`: the call asks nothing and answers "not configured". `corvid check` on a file outside its project would warn of every server. Filed.
- A server named at run time is not counted. Filed (narrowing).
- W0102's hint said `corvid fmt` adds `reviewers: may_repeat`; fmt only sees `approve` tokens, so the hint now says it does so where the steps are `approve` statements.

**Tested.**

- `runtime_approval_steps` (checker, 5 tests): an untrusted MCP call satisfies `@approval`; a trusted server and a program with no `corvid.toml` still give E0108; W0103's exact message, hint and stops-compiling flag; an `approve` plus an untrusted call is W0102 naming `LookUp, mcp:search:lookup`; a confidence-gated tool is a step. With the new step detection switched off, 4 of the 5 failed (the fifth holds behavior that did not change).
- `a_served_action_reaches_its_mcp_servers` (real stdio MCP server, `corvid mcp serve`): `corvid check` gives no E0108 and one W0103, for the action without `@approval`; served, the action whose only step is the outside call is held, listed as `mcp:reviewed:explain` with its arguments, approved once, and answers. With the detection off it failed on E0108.
- Also passing: all of `corvid-types --lib` (670), `approval_step_rules`, `error_reference` (errors.md regenerated), `approval_policy_error_says_why`, `shared_actions`, `corvid-runtime` mcp unit tests and `mcp_integration`, `corvid-vm` confidence tests, `upgrade_preview`, `a_route_calls_mcp_servers_alike_on_both_servers` (both servers), `serve_approval_as_shown`, `several_approvals_in_one_request`; `cargo check --workspace`.
- `corvid check` over `examples/`: no example newly warns (W0102 or W0103) or fails. Five fail as they do on `main`, for reasons unrelated to this change (four `observability_prompts` files do not parse; `refund_bot.cor` E0250).

**Not tested.** A built server holding an action whose only approval step is an untrusted MCP call (the checker rule is shared; the held-request path for a built server was not run). The tests under `corvid-driver/tests/native_*` were left to CI.
