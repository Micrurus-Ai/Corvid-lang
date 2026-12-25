# A server named at run time is counted

A call to an MCP server whose name is chosen when the program runs may reach a server `corvid.toml` does not trust. The compiler cannot know which one, and it does not assume a trusted one: whenever `corvid.toml` declares any server without `trust = "autonomous"`, such a call counts as an approval step, as a call that names an untrusted server does.

```corvid-fragment
import "std:mcp" use mcp_call

@approval(role: "reviewer", risk: "outside_tool", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action look_up(server_name: String, q: String) -> Result<String, String> requires permission("board.edit"):
    return mcp_call(server_name, "lookup", q)
```

- The `@approval` is valid with no `approve` of its own. Without it, warning `W0103` names every untrusted server the call may reach, and says to add `@approval(...)` or to trust each of them.
- With every declared server trusted, or none declared, the call asks nothing and is not a step.
- In `W0102`'s list of steps the call shows as `mcp:...:lookup`.

An `approve` written in an imported module now counts as one written in the entry point's own file: the entry point needs `@approval(...)` for it (error `E0108` without one), it counts toward `reviewers:`, and a role it names with `by` must be declared and able to decide.
