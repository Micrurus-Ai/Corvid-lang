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

**Tested.** See the pull request; the same list is kept here once it is final.
