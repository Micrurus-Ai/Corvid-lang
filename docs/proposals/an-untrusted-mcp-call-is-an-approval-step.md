# An untrusted MCP call is an approval step

Readiness items 343 and 367. Status: built.

## The problem

A call to an MCP server that `corvid.toml` declares without `trust = "autonomous"` asks a person before it runs. The runtime knew that; the checker did not read `[mcp.servers.*]`. So:

- an action whose only approval was such a call could not declare `@approval(...)` (error E0108 said it had no `approve`), and had to add an `approve` of its own, so the reviewer approved the same request twice;
- an action with no `@approval` that made such a call passed `corvid check`, then refused every served call ("approval denied for MCP call ...");
- warning W0102 (several steps and no `reviewers:`) counted only `approve` statements, never a step the runtime asks for itself.

## The design

```corvid-fragment
import "./mcp/search" as search

@approval(role: "reviewer", risk: "outside_tool", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action look_up(q: String) -> Result<String, String> requires permission("board.edit"):
    return search.lookup(q)
```

```toml
[mcp.servers.search]
command = ["search-server"]
```

`search.lookup` is the wrapper `corvid add mcp search` writes: it calls `mcp_call("search", "lookup", ...)`. The checker now reads which servers `corvid.toml` trusts, through `McpServerEntry::is_autonomous` and `McpConfig::asks_approval` in `corvid-types`. The runtime's `servers_from_config` reads `trust` through the same function, so the two cannot disagree. (The checker cannot call `corvid_runtime::mcp::servers_from_config` itself: `corvid-runtime` depends on `corvid-types`, not the other way. The decision was lifted to where both can call it.)

A call the runtime asks a person about itself is an approval step, as an `approve` is:

| Step | Where the runtime asks | Counted |
| --- | --- | --- |
| `approve X(...)` | `approval_gate_by` | yes, as before |
| a call to an MCP server declared without `trust = "autonomous"`, named by a literal | `approve_mcp_call` | yes, new |
| a call to an MCP server named at run time, when `corvid.toml` declares any server without `trust = "autonomous"` | `approve_mcp_call` | yes (point 5) |
| a call to a tool whose effect is `trust: autonomous_if_confident(T)` | the interpreter's confidence gate | yes, new |
| a store write under `policy approval_required: true` | `store_dispatch` | no source reaches one today; only a host embedding a built library does |

A step is found through the agents the entry point calls, in its own file and in the modules it imports (the MCP wrappers live in one).

So:

1. An entry point that can reach such a step may declare `@approval(...)`; E0108 no longer fires for it. One that declares it must be reached by a signed-in caller, as with an `approve`.
2. Such a step counts toward W0102.
3. An entry point with no `@approval` that can reach an untrusted MCP call is warned, **W0103**, naming the call, the server and both fixes. A program like that compiled before, so it is a warning now and an error after the period in [what may change](../stability.md); it is on `STOPS_COMPILING`, so `corvid upgrade check` lists it. A confidence-gated tool without `@approval` is not warned: below its gate the runtime asks the terminal or a host's approver, and a served call that is sure enough runs; that is unchanged.
4. **No `corvid.toml`, or a server it does not declare:** the call asks nothing at run time (it answers "MCP server `x` is not configured"), so it is not a step, and the checker says nothing. A warning that a called server is not declared is left for later: `corvid check` on a file outside its project would warn of every server, and `corvid add mcp` writes the entry with the wrapper.
5. **A server named at run time** (not a literal) cannot be known when checking. It counts as a step whenever `corvid.toml` declares at least one server it does not trust: the name may pick that server, and assuming it picks a trusted one would be trust nobody declared. With every declared server trusted, or none declared, it asks nothing and is not counted. W0103 for such a call names every untrusted server it may reach, and its label in W0102 is `mcp:...:<tool>`. Refusing a run-time name unless the call site declares it was considered and not chosen: it would need new syntax at every such call for what `@approval` already says (readiness 383, `dev-log/2026-12-25-a-server-named-at-run-time-is-counted.md`).
6. **An `approve` in an imported module** counts as one in the entry point's own file: it lets the entry point declare `@approval`, an entry point without one that reaches it is E0108, it counts toward W0102, and a role it names with `by` must be declared and able to decide (reported at the entry point, since the statement is in another file). Whether an entry point reaches an `approve` at all is answered by the same walk that counts its steps; the separate walk that answered it before, and did not follow a call into a module, is gone.

## The three tiers

- **Backend:** the checker now knows what the runtime will ask, from the same reading of `corvid.toml`.
- **Interface:** the approvals page already shows `mcp:<server>:<tool>` with its arguments; a reviewer now decides once instead of twice.
- **AI:** an assistant calling the action through its declared tool gets the same held request; nothing about what an AI can call changed.

## Alternatives

- **Make the missing `@approval` an error now.** It is the right end state, but a program that compiles today would stop: a warning first (`docs/stability.md`).
- **Read `corvid.toml` a second time in the checker.** Two readings drift. The checker reads the `CorvidConfig` the driver already passes it.
- **A new attribute that says "this action calls untrusted tools".** A second spelling for what `@approval` already says.

## Native code

The checker runs before either engine, so a built program gets the same rule. A built server asking for an untrusted MCP call's approval in a held request is the runtime's existing path (`a_route_calls_mcp_servers_alike_on_both_servers`); a built server holding an action whose only step is an MCP call was not run in this slice.
