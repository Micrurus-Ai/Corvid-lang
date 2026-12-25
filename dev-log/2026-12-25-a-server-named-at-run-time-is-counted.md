# A server named at run time is counted

Readiness item 383 (found with 343/367, #1274). Design: point 5 and point 6 of [an untrusted MCP call is an approval step](../docs/proposals/an-untrusted-mcp-call-is-an-approval-step.md).

**What.**

- **A server named at run time.** `mcp_call(name, ...)` with a server that is not a literal now counts as an approval step whenever `corvid.toml` declares at least one server without `trust = "autonomous"` (`checker/runtime_approvals.rs`, `untrusted_mcp_call`). With every declared server trusted, or none declared, it is not a step, as before. `AskedByRuntime::UntrustedMcp.server` is now `Option<String>`; its W0102 label is `mcp:...:<tool>`. `McpConfig::untrusted_servers` (config.rs) is the one list of servers that ask, read through the same `is_autonomous` the runtime uses.
- **W0103 for such a call** names every untrusted server the call may reach and says, in its help, to trust each of them or add `@approval`. The variant's fields changed from `server` to `servers` and `named_at_run_time`.
- **An `approve` in an imported module.** `approval_steps.rs` counts an `approve` wherever the walk reaches it, root file or imported module, and records whether any `approve` is reachable (`ApprovalSteps::approves`). A role named with `by` in a module is checked like one in the root, and its error is reported at the entry point's `@approval` (the statement's span is in another file).
- **One walk, not two.** `block_reaches_approval` and its two helpers in `decl.rs` (about 300 lines) answered only "is an `approve` reachable" with a second call-graph walk that did not follow modules. They are deleted; `check_approval_clause` reads `steps.approves` from the walk that already counted the steps. The two walks visited the same statements and expressions (`corvid_ast::visit` covers every variant `expr_reaches_approval` matched) and followed agents the same ways (binding, method on a struct), so nothing else changed.

**The rule chosen, and why.** Of the two choices in the brief, (a) count a run-time name as possibly untrusted, or (b) refuse a run-time name at check time unless the call site declares it, (a) was chosen:

- It assumes no trust nobody declared ("no hidden defaults"): the call is treated as one that asks whenever any declared server asks.
- It needs no new syntax. `@approval` already says who decides; (b) would need a new declaration at every such call for the same thing, against "syntax as simple as it can be".
- It refuses nothing that compiled. A program with a run-time name and no `@approval` gets W0103, the warning a literal untrusted server already gets, on the same path to an error.
- It is exact in the direction that matters: an action that may reach an untrusted server cannot drop out of the approval rule, and an action whose every possible server is trusted is not burdened.

**Stability.** A run-time-named call with no `@approval` is a new warning (W0103, already on `STOPS_COMPILING`), so it follows the warning-first rule. An entry point with no `@approval` that reaches an `approve` in an imported module is now E0108 at once, as one reaching an `approve` in its own file always was: the "New refusals" rule of `docs/stability.md` (an approval nobody could give). Release note: `docs/releases/next-a-server-named-at-run-time-is-counted.md`.

**Other sessions.** The `ask`/`choose` check (branch a-served-action-cannot-ask-a-terminal) works in `checker/decl.rs` too. This change touches `check_agent`'s action block (two lines removed) and `check_route`, plus the deleted helpers at the end of the file; no function was added there.

**Found.** `corvid build` prints no warnings at all (`build_cmd.rs` renders only `out.diagnostics`, the errors), so W0103, W0102 and every other warning are shown by `corvid check`, `run` and `serve` but not by `build`. Filed in the pull request for the readiness list.

**Tested.**

- `runtime_approval_steps` (checker, 7 new tests, 12 in all): a run-time-named server satisfies `@approval` (no E0108); without `@approval` it is W0103 with the exact message and a hint naming `[mcp.servers.search]`; with every server trusted it asks nothing (E0108 with a policy, no W0103 without); with an `approve` it is W0102 naming `LookUp, mcp:...:lookup`; an imported `approve` satisfies `@approval` and is E0108 without one; it counts in W0102 (`mcp:search:lookup, Refund`); a role it names with `by` that is not declared is refused. With the checker change reversed (`git apply -R`), 6 of the 7 failed; the seventh (all servers trusted) holds behaviour that did not change.
- `an_approval_step_found_anywhere_is_counted` (CLI, 3 tests): `corvid check` and `corvid build` both refuse an action with no `@approval` reaching an imported `approve` with E0108; with `@approval` it checks; a run-time-named server through `std:mcp` is one W0103 naming `search` under `corvid check`, and nothing with `@approval`. Not run against the old code.
- Also passing: all of `corvid-types --lib` (681); `error_reference` (errors.md regenerated); `upgrade_preview`; `messages_name_no_internal_tasks`; `a_served_action_reaches_its_mcp_servers` (real stdio MCP server); `corvid-driver` `approval_policy_error_says_why` and `shared_actions`.
- Corpus gate: only `tests/corpus/should_fail/tier_disagree.cor` diverges. The command exited 0 in this run, not 1; the divergence printed is the deliberate fixture's.
- Grep for non-literal `mcp_call` names: two tests (`a_route_calls_mcp_servers_alike_on_both_servers`, `corvid-driver/tests/native_mcp_calls`). The route test's `/search` route now gets W0103 for its run-time name; it asserts answers, not warnings. The native test's caller is a plain agent, not an entry point, so nothing changes for it. No example or corpus file names a server at run time.

**Not tested.** `a_route_calls_mcp_servers_alike_on_both_servers` and the `corvid-driver/tests/native_*` tests (they build native servers; left to CI). A built program whose only step is a run-time-named call was not built and run: the checker rule is shared, and the run-time approval at the call is unchanged. `cargo check --workspace` was not run separately; every crate touched was compiled by the tests above.
