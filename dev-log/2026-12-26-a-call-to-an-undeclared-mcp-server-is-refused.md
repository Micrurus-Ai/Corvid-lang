# A call to an MCP server the project does not declare is refused when checked

Market-readiness item 377, filed with 343 (#1274).

## What was wrong

A call `mcp_call("noets", ...)` to a server the project's `corvid.toml` does not declare checked clean. Every run of the call answered `Err("MCP server `noets` is not configured — add [mcp.servers.noets] to corvid.toml")`, on the interpreter and in a built program. A typo in a server name, or a module copied from another project without its entry, was found only when the call ran.

## What changed

- `corvid-types/src/checker/mcp_servers_declared.rs` (new): `refuse_undeclared_mcp_server`, called at the top of `check_call`. When a `corvid.toml` was found, the call is `mcp_call` and its first argument is a string literal the `[mcp.servers.*]` table does not name, it is error **E0290** (`TypeErrorKind::McpServerNotDeclared`) at the literal. A call checked twice is refused once.
- `runtime_approvals.rs`: the test "is this a call of `mcp_call`" (by its name, its `use` name, or `alias.mcp_call`) was inline in `asked_by_runtime`; it is now `calls_mcp`, used by both the approval-step count and the new check. `string_literal` is shared the same way.
- `config.rs`: `McpConfig::declared_servers`, the sorted names of the table. The runtime reads the same table (`corvid_runtime::mcp::servers_from_config` keeps every entry by its key), so the checker and the runtime agree on what is declared from one parse, `CorvidConfig`, loaded by the same `load_corvid_config_for` both use.
- The checker keeps the path the configuration was read from (`CorvidConfig::source`) to name the file in the message.
- Message: "this calls the MCP server `noets`, which `<path>/corvid.toml` does not declare, so the call would answer "not configured" every time it runs; it declares `notes`". Help: "if you meant `notes`, write that name; otherwise declare the server: run `corvid add mcp noets --url <address>` (or `--cmd <program>` ...), or add `[mcp.servers.noets]` to `<path>` with `url = "<address>"` or `command = ["<program>"]` under it". The close name uses the checker's existing `closest_declared_method` (edit distance up to 2).
- `docs/reference/stdlib/mcp.md` says it; the error reference is regenerated.

## Decisions

- **An error, not the warning the item first proposed.** With the configuration the program is checked against, the call can never succeed: it is a mistake all along, which the stability page's "new refusals" rule treats as a fix, listed in the release notes. A warning would let `corvid build` ship a call that fails every time. This follows how a schedule missing its policy (E0283) and an unserveable page (E0744) are refused.
- **No `corvid.toml`: stays a run-time answer, and the checker says nothing.** The REPL, the playground, `compile` with no file, the tour, and a file outside any project have no project to say what it declares. Refusing there would refuse every literal MCP call in the tour and the playground, and a built program may be given its configuration only when it runs (`CORVID_CONFIG`). A project that has a `corvid.toml` never passes silently.
- **A server named at run time stays a run-time answer** (`mcp_call(name, ...)`): which name it is cannot be known here. That is the case `native_mcp_calls.rs` exercises with `nowhere`, so that test is unchanged.
- **Checked where the call is written.** Each imported module is checked with the same configuration by the driver, so a call in a module `corvid add mcp` wrote is refused in that module's file. The root check also catches `alias.mcp_call("x", ...)` written in the root.
- **Code E0290**, clear of E0274 (#1394), E0284 (#1395) and the codes between them, which other open work is choosing from.

## Found on the way

- A built program run with a different configuration (`CORVID_CONFIG`) than the project's `corvid.toml` is checked against the project's file. A server added only to the run-time file is refused at build. This is the intended reading (the project's file is the declaration), and is said here, not filed.

## Tests

- `crates/corvid-types/src/tests/mcp_servers_declared.rs` (7 tests): refused by name with the file, the declared names, the close name and the lines to add, pointing at the literal; an empty table says "it declares no MCP server"; a declared server, a server named at run time, no `corvid.toml`, and a tool of another name are not refused; `tools.mcp_call("noets", ...)` through an imported module is refused. With the call to `refuse_undeclared_mcp_server` commented out, the three refusal tests failed and the four others passed.
- `crates/corvid-cli/tests/an_undeclared_mcp_server_is_refused_when_checked.rs` (2 tests): `corvid check` in a project whose `corvid.toml` declares `notes`, with a module calling `noets`, fails with E0290 naming the module file, `notes`, and the fix; it passes once `noets` is declared.
- `runtime_approval_steps::a_server_named_at_run_time_asks_nothing_when_every_declared_server_is_trusted` declared only `notes` while its program's `ask` calls `search` by name: it now gets E0290, as it should. The test now declares `search` as trusted too, which is what it meant ("every declared server trusted").

## Tested

See the pull request for the exact `test result:` lines.

## Not tested

- The native-building MCP tests (`native_mcp_calls`, `config_location`, `a_generated_mcp_module_runs_alike_on_both_tiers`, `a_route_calls_mcp_servers_alike_on_both_servers`) were not run locally; their programs name declared servers or name them at run time, and CI runs them (`full-ci`). The refusal is a checker rule, so it is the same for every engine: nothing runs past a failed check.
- The language server and the playground were not run; both check with no `corvid.toml` or with the project's, and the rule is in the checker they share.
