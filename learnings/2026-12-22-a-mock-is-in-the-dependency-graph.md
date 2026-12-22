# The compiler's answer about a tool names the test file that mocks it

`callers_of`, the question an assistant asks `corvid mcp serve`, now lists each test file's `mock` of a tool or prompt, with the use `mock`, held by `mock lookup` or `mock ai.lookup`, at the line where the mock names it. Both spellings are found: `mock lookup(...)` for a tool declared in the file or brought in with `use`, and `mock ai.lookup(...)` for a module imported whole. A call inside a mock's body or a fixture's body is now found too.

`impact_of_change` reads the same search, so a change to `ai.lookup` names the test file that replaces it, and a change to a mock is named as `mock ai.lookup`, with the calls it stands in for.
