# A built server lists an assistant's tools

The listing half of [built servers serve assistants](../docs/proposals/built-servers-serve-assistants.md), slice 2. Running a listed tool is readiness item 294.

**What.** A built server now answers `POST /mcp`, the Model Context Protocol over HTTP, the way `corvid serve` does. It answers `initialize`, `ping`, a notification and `tools/list`, an unknown method, and a tool the person may not call. Callers come through a session or a grant, and every refusal of the caller matches. At build time the offered tools are worked out from the application contract by `corvid_abi::assistant_tools::offered`, which gives each tool's name, description and input schema. That list is carried in the runner's table. The runner answers with `corvid_runtime::assistant_answers`.

**Decided.**

- **Where the tool list is computed.** It is worked out once at build time from the contract, not on each request. The contract is what `corvid serve` also reads, and a built server does not ship it.
- **What a call to a listed tool gets.** It is refused with `501 assistant_calls_not_built`, naming the action and where it runs. It is not answered as an unknown tool, because that would tell the assistant the action does not exist. It also does not run without the checks `corvid serve` makes. A call to a tool the person may not call is still answered as unknown, on both servers, so the refusal never confirms that an action exists.
- **The bearer header.** The built server now reads a grant's `Authorization: Bearer` header in one generated function, `grant_bearer`, which both `/mcp` and `/actions/<name>` use. Before this there was one inline copy.

**Single source of truth.** `corvid_abi::assistant_tools::tool_input_schema` is the tool-schema rewrite that `corvid serve` keeps in `serve_cmd/assistant_endpoint.rs`. Until `corvid serve` calls the shared one there are two copies. The pair test holds them together: it compares every `tools/list` answer whole, input schemas included. Desktop has been asked about moving `corvid serve` onto the shared code, and that change waits for its answer, because `serve_cmd` is Desktop's area.

**Tested.**

- `an_assistant_lists_the_same_tools_on_both_servers` sends both servers the same 15 calls, compares the answers whole, and holds the results to what `corvid serve` answers:
  - the editor sees three tools, a person without the role sees one, and a grant sees only what it names;
  - signed out gets `401`, a missing CSRF token `403`, and an unknown grant `401`;
  - a tool beyond the person or beyond the grant is answered as one that does not exist.
  
  It also checks that a listed tool runs under `corvid serve` and is refused by name on the built server.
- `a_person_makes_and_revokes_a_grant_alike_on_both_servers` still passes after the bearer header moved into `grant_bearer`.
- `corvid_abi::assistant_tools`'s unit test of the schema rewrite.
- Library tests of `corvid-runtime`, `corvid-abi` and `corvid-driver`, and `cargo check --workspace --all-targets`.

**Not tested.** A program that offers an action to assistants but declares no `identity` block, on the built server. `corvid serve` answers `401` there, and the runner refuses the same way, but no test compares the two. Windows: CI's Windows job runs this test.
