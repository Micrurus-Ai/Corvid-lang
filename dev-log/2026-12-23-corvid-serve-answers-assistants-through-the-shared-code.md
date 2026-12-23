# `corvid serve` answers assistants through the shared code

**What changed.** `corvid serve` no longer keeps its own copy of what it tells an assistant. The built server already answered `/mcp` and decided confirmations through shared code. Serve now calls the same code:

- `tools/list` shows each offered action's description and input schema from `corvid_abi::assistant_tools::offered`. Serve's own `tool_input_schema` is deleted.
- The JSON-RPC replies, the unknown-tool error, an action's answer as a tool result and a refused input as a tool error come from `corvid_runtime::assistant_answers`. `mcp_protocol.rs` is deleted, and the compiler's MCP server (`corvid mcp serve`) answers through `assistant_answers` too.
- Holding a call and the person's decision on it come from `corvid_runtime::assistant_confirmations`: `hold`, `decide`, `did_not_run` and `trace`. Serve's `activity_log::decided` and `refused`, used only here, are deleted.
- `POST /actions/<name>` under a grant that names the action at `confirm` answers `assistant_answers::confirmation_required`.

What stays serve's own is running a confirmed call: decoding its kept inputs, checking the action's `requires` fresh, and running it through serve's `execute`, as the built server runs it through its own route.

This is slice 1 of [built servers serve assistants](../docs/proposals/built-servers-serve-assistants.md), readiness item 296. It was made with the agreement of the session that owns `corvid serve`.

**No answer changed.** Each piece was compared with the shared function before replacing it. Two looked as if they might differ:

- A refused input. Serve said its `detail`, else "the input was refused". The shared `refused_tool` says `detail`, else `error`, else the given words. Every refused-input body carries a `detail` (`corvid_public_json::action_input_refusals`, `calc_rule_answers`), so the words are the same.
- Deciding without a session store. Serve treated a grant as no longer live. Deciding is reached only after signing in, which needs the store, so the new branch (answering unknown) cannot be reached.

**Tested.** All passed unchanged:
- the assistant pair test (40 calls on both servers) and the grant pair test;
- `serve_actions` (25), `serve_activity` (5), `serve_durable_runs` (15);
- `act_remote`, `compiler_mcp` (8), `the_board_tells_an_assistant_what_is_selected`, `reading_club`, `package_help`;
- `native_routes` (30) and serve's own unit tests (450);
- `cargo check -p corvid-cli --all-targets`, clean.

**Not tested.** The branch for deciding without a session store, which cannot be reached.
