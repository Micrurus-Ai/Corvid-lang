# `corvid serve` reaches the MCP servers in `corvid.toml`

A served action can call an outside MCP tool. `corvid serve` reads `[mcp.servers.*]` from the project's `corvid.toml`, as `corvid run` and `corvid test` do. Before, every such call under `corvid serve` was refused as "MCP server `prices` is not configured", with the entry in the file.

```toml
[mcp.servers.prices]
command = ["prices-mcp"]
trust = "autonomous"

[mcp.servers.reviews]
command = ["reviews-mcp"]
# untrusted by default: every mcp_call is approval-gated
```

What a call does under `corvid serve`:

| The server | Where the call is made | What happens |
| --- | --- | --- |
| Trusted (`trust = "autonomous"`) | anywhere | the call runs, and answers what `corvid run` answers |
| Untrusted | an action or route declared with `@approval(...)`, by a signed-in caller | the request waits in the approval queue as `mcp:reviews:<tool>`; once a reviewer approves it on the approvals page, it runs |
| Untrusted | anywhere else | refused, as an `Err` value: "approval denied for MCP call `<tool>` on untrusted server `reviews` (mark it trust = "autonomous" in corvid.toml to skip approval)" |

Nobody sits at a server's terminal, so an untrusted call is never made without a person's yes.

Today the compiler does not count an untrusted call as an `approve`, so an action declared with `@approval(...)` also needs an `approve` statement of its own, and the reviewer approves two steps: that statement, then the outside call. Counting the call itself is planned.

```corvid-fragment
@approval(role: "reviewer", risk: "outside_tool", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action rate_review(review: String) -> String requires permission("reviews.rate"):
    approve RateReview(review)
    return match reviews.rate(review):
        Ok(rating) -> rating
        Err(why) -> "not rated: " + why
```

**Where it runs.** `corvid run`, `corvid test` and `corvid serve`. A built program does not call MCP servers yet: `corvid build`, with or without `--target server`, refuses a program that calls `mcp_call`, at build time and by name. Calling them from native code is planned.
