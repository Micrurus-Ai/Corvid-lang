# A corvid.toml that does not parse stops the program

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A project's `corvid.toml` that exists but does not parse now stops every command that reads its settings, naming the file, the line and the column where TOML stopped:

```text
error: `corvid.toml` cannot be read at line 2, column 8: invalid string, expected `"`, `'`. Fix the file so it parses; until it does none of its settings would apply, so nothing runs
```

`corvid check`, `corvid run`, `corvid build`, `corvid test` and `corvid serve` already refused such a file when they compiled the program (`E0245`). What changes is everything that read the project's settings without compiling first, which took a file that does not parse for no file at all:

| Command or setting | Before | Now |
| --- | --- | --- |
| `corvid test dimensions` | "no corvid.toml found", checked the built-in dimensions only, and passed | refused, naming the file and line |
| `corvid mcp regen <name>` | "no `[mcp.servers.<name>]` in corvid.toml" | refused, naming the file and line |
| `corvid run --record`, the answers folder | answers recorded beside the source file | refused |
| `corvid import-summary`, `corvid audit` | summarised without the project's settings | refused |
| the skills check before `corvid check` and `corvid run` | skipped | refused |
| a runtime built through the driver library (`apply_project_config`, `load_mcp_servers`, `load_http_egress_policy`, `load_http_trust`, `load_rag_embedder`, `load_recorded_answers`, `answers_dir_for`) | `[http] allow`, `[http] trust`, `[io] root`, MCP servers, the embedder and the answers line read as unset | refused, naming the file and line |

`load_mcp_servers`, `load_http_egress_policy` and `answers_dir_for` now return a `Result`.

A project with no `corvid.toml` runs as before.

## Who is affected

A project whose `corvid.toml` does not parse, using one of the commands above, or an embedder calling one of the driver functions above. It now stops with exit code `1`, or gets an `Err`, naming the file.

## What to do

Fix the line the message names. `corvid.toml` is TOML, and a key Corvid does not know in a table it reads is refused, so a misspelt key is named the same way.
