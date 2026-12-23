# A built server serves assistants: `/mcp` and the person's confirmation

Status: proposed 2026-12-23. Slices below.

## What is missing

Under `corvid serve`, an action whose first line is `assistants: confirm "..."` or `assistants: allow "..."` is offered to assistants at `POST /mcp`, the Model Context Protocol over HTTP. An assistant lists the actions it may call (`tools/list`), and calls one (`tools/call`). A call the source or the grant offers at `confirm` is held for the person, who decides it at `POST /__confirmations/<id>/confirm` or `/decline`. A call offered at `allow` on both runs at once, as the person.

A built server serves none of it. An assistant with a grant can call `POST /actions/<name>` at `allow`, and a `confirm` grant is answered `501 confirmations_not_built`. So a program that offers its actions to assistants must be run under `corvid serve` to be used by one: the defining advantage of Corvid (a person and an assistant use the application through the same typed actions) stops at the built server.

## The design, in a program

Nothing in the language changes. This program, built with `corvid build --target=server`, answers the same calls as under `corvid serve`:

```corvid
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action pin_card(card: Int, by: Caller) -> String requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    return by.id + " pinned it"

action tag_card(card: Int, tag: String) -> String requires permission("board.edit"):
    assistants: confirm "Tag a card."
    return tag
```

- `POST /mcp` with `initialize`, `ping`, `tools/list`, `tools/call`, through the person's session (cookie and CSRF) or a grant (`Authorization: Bearer`).
- `tools/call` on `tag_card` holds the call for confirmation and answers `confirmation_required` with the two paths.
- `POST /__confirmations/<id>/confirm` from the same person runs it and answers as `POST /actions/tag_card` does; `/decline` drops it.
- `tools/call` on `pin_card` runs it at once and answers `{"status": "done", "result": ...}`.
- `POST /actions/tag_card` with a `confirm` grant answers `403 confirmation_required`, as under `corvid serve`, in place of `501`.

## How native code runs it

The built server does not link the runtime, so, as for sign-in, approvals and grants, it hands each of these requests to its runner with a variable set (`CORVID_ASSISTANT`) and the request on standard input. The runner checks the caller as every signed-in route is checked, then answers from code shared with `corvid serve`:

- **What is offered.** Each offered action's name, description (with its retirement, when retired) and input schema is worked out once at build time from the application contract, by the code `corvid serve` uses (`corvid_abi::openapi::action_input_schema` and the tool schema rewrite now in `serve_cmd/assistant_endpoint.rs`), and carried in the runner's table. The rewrite moves into a shared crate so both read one copy.
- **The protocol.** `initialize`, `ping`, the error codes, and turning an action's answer into a tool result (`done`, `approval_required`, or a tool error) move from `corvid-cli` (`mcp_protocol.rs`, `tool_result`) into `corvid_runtime::assistant_answers`.
- **Holding a call.** Recording the pending confirmation (the activity entry, the waiting request, its 15-minute window, the trace) and deciding it (the same person and tenant only, once, expired, grant no longer live, declined) move into `corvid_runtime::assistant_confirmations`, over the activity store both servers already share. A server supplies only "run this action with these inputs, as this person".
- **Running the action.** A compiled handler cannot be called back into from the runner's own `main`, so a confirmed or allowed call runs in a run of its own: the runner starts itself again with the action's inputs as held arguments, as a held request runs once approved (`held_run_exports`). Its answer comes back as one line and is relayed, or wrapped as a tool result.

`corvid serve` adapts to the shared code in refactor commits of their own; no answer under it changes.

## The three tiers

- **Backend.** The same action, its `requires`, its input rules and its record serve the person, their page and their assistant on either server.
- **Interface.** The person's history shows what their assistant asked and what they decided, from the one activity store, whichever server answered.
- **AI.** An assistant reaches a production deployment through the declared actions, with the same checks: a built program no longer needs `corvid serve` beside it to be used by one.

## Alternatives

- **Keep `/mcp` under `corvid serve` only, and say so.** Rejected: rule 21 holds a feature done only when both run it, and an assistant is half of what an action is for.
- **Link the runtime into the generated server.** Rejected here as elsewhere: the built server's design keeps the runtime in the runner, and every other route already reaches it that way.
- **Answer `tools/call` at `allow` inside the runner that answers `/mcp`.** Not possible: the compiled handler runs from the runner's `main`, which cannot be re-entered. A run of its own is how approvals already do it.

## Slices

1. **The shared code.** Lift the protocol answers, the tool schema rewrite, and holding and deciding a confirmation into shared crates, with `corvid serve` calling them. Refactor commits, no change in behavior, held by `serve_actions` and `serve_activity`.
2. **Listing.** The runner's table carries the offered tools. The built server hands `POST /mcp` to the runner, which answers `initialize`, `ping`, `tools/list`, an unknown method and a notification. Pair test: the same session and grant list the same tools on both servers.
3. **Holding and deciding.** `tools/call` at `confirm` is held; `/__confirmations/<id>/confirm` runs it in a run of its own, `/decline` drops it; `POST /actions/<name>` with a `confirm` grant answers `403 confirmation_required`. Pair test over every refusal: another person, expired, revoked grant, decided twice, inputs refused.
4. **Running at `allow`.** `tools/call` at `allow` runs at once in a run of its own and answers a tool result, `approval_required` included. Pair test.

Each slice runs on both servers before the next starts, with a test that sends both the same calls.

## Out of scope

- A confirmation page drawn by the server: the person's history page decides it today under both.
- Streaming tool results, which `corvid serve` does not send either.

## Stability

Nothing a program or its data depends on changes ([what may change](../stability.md)): no syntax, no new answer under `corvid serve`, and the activity store's tables are read as they are.
