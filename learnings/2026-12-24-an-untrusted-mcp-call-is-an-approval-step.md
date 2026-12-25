# An untrusted MCP call is an approval step

A call to an MCP server that `corvid.toml` declares without `trust = "autonomous"` waits for a person before it runs. The compiler now knows that, from the same reading of `corvid.toml` the runtime uses, and treats the call as an approval step, as it treats an `approve`.

```corvid-fragment
import "./mcp/search" as search

@approval(role: "reviewer", risk: "outside_tool", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action look_up(q: String) -> Result<String, String> requires permission("board.edit"):
    return search.lookup(q)
```

- The action needs no `approve` of its own. Served, the request waits as `mcp:search:lookup`, and one reviewer's yes runs it.
- An `approve` plus such a call are two steps, so `@approval` must say `reviewers:` (warning `W0102`). A confidence-gated tool counts as a step too.
- An action or route with no `@approval` that can reach such a call is warned (`W0103`): nobody can approve it, so the call is refused every time. Add `@approval(...)`, or write `trust = "autonomous"` under the server. It becomes an error after the stability period.
- A server named at run time, not with a literal, counts whenever `corvid.toml` declares a server it does not trust (see `2026-12-25-a-server-named-at-run-time-is-counted.md`). A server `corvid.toml` does not declare asks nothing, so it is not a step.
