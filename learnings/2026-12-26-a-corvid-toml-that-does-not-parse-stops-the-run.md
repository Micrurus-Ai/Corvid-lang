# A corvid.toml that does not parse stops the run

A project's `corvid.toml` that exists but is not valid TOML, or has a key Corvid does not know in a table it reads, stops every command that reads the project's settings. The message names the file, the line and the column:

```text
error: `corvid.toml` cannot be read at line 2, column 8: invalid string, expected `"`, `'`. Fix the file so it parses; until it does none of its settings would apply, so nothing runs
```

A compile shows the same thing as `E0245`, at the top of the program.

No `corvid.toml` at all is not an error: the built-in behaviour applies, as the source allows. A file that does not parse is never treated as no file, because every setting in it would then read as unset: `[http] allow`, `[http] trust`, `[io] root`, MCP servers, the embedder, the answers line and budgets.

This holds for `corvid check`, `corvid run`, `corvid build`, `corvid test`, `corvid serve`, the jobs commands, `corvid test dimensions`, `corvid mcp regen`, `corvid run --record`, `corvid import-summary` and `corvid audit`, and for the driver functions an embedder calls to build a runtime (`apply_project_config` and the `load_*` functions beside it). A built program refuses to start on a carried `corvid.toml` it cannot read, as before.
