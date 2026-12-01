### A retired action's reason reaches every tier (RD-2)

From the one `@retired("…")` line on an action: the application contract carries the reason as the action's optional `retired` string (frontend's choice in review item 20, since a move off an action can be a query or several calls, which one replacement name cannot say); the TypeScript client writes `@deprecated <reason>` on the action's method, escaping `*/`, so an editor strikes through each call; and an assistant offered the action reads `This action is retired: <reason>` after its description. Only the TypeScript client generates action methods; the other SDKs only check action types, so none of them needs a marker.

**Proof:** `a_retired_actions_reason_reaches_the_contract_and_the_client` in `crates/corvid-driver/tests/retired_declarations.rs`.
