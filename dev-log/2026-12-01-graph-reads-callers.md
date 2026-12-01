# 2026-12-01: `corvid graph` finds an action's forms through the one search for uses

**What shipped.**
- **One search, built once:** `corvid_driver::callers::UseSearch` reads the program and its module graph once, and `uses_of(name)` answers for any declaration. `callers_of` is now `UseSearch::new(..)?.uses_of(name)`, unchanged for `corvid callers` and the compiler-questions MCP tool.
- **The graph reads it.** An action's `used_by` (its `form_for` and `button_for` sites) comes from that search. The graph's own name-matching walk, `action_builders`, is removed.
- **A use names its holder's graph id:** an agent's or action's name, or a route's `server:METHOD path`. `agent_graph::route_id` is the one function that writes a route's id, used by both. The id is not serialized, so the callers JSON is unchanged.

**Why.** The graph matched an action's name as text, in the root file only. So a form in another module, or one written `alias.action`, was missed, and it was a second copy of part of `callers_of` that could drift from it.

**Decisions.**
- **Read once, asked per action,** so a program with many actions is parsed once, not once per action.
- **A form site's column is now the action argument's column, not the call's,** because that is where the search finds the use. Its line is unchanged, and the text output shows only the line.

**Across the tiers.** The forms and buttons a page uses, the routes and agents holding them, and an assistant's exposure all come from one resolver-backed search. A coding AI asking "who calls this action" (CQ-2) and a reader of `corvid graph` now get the same answer.
