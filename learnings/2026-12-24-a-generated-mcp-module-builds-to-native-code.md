# A module from `corvid add mcp` builds with `corvid build`

The module `corvid add mcp` writes now runs the same on the interpreter and built to native code. Each tool's arguments are a record that the wrapper writes as JSON with `to_json()`:

```corvid
type SearchIssuesArguments:
    @json(key: "per-page")
    per_page: Int
    query: String

public agent search_issues(per_page: Int, query: String) -> Result<String, String>:
    return mcp_call("github", "search-issues", SearchIssuesArguments(per_page, query).to_json())
```

Before, the wrappers built their arguments with the JSON builder, which native code does not run, so `corvid build` refused a program that imported the module.

A module made earlier still runs with `corvid run`. `corvid build` refuses it with a sentence that says to run `corvid mcp regen <name>`, which rewrites it. The wrappers keep their names and parameters, so code that calls them does not change. Two tools whose names read alike, such as `list-items` and `list_items`, now get `list_items` and `list_items_2`; before, the module did not compile.

A native build that refuses a feature now suggests `corvid run --target interpreter`. It used to suggest `--tier interp`, which `corvid run` does not accept.
