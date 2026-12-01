# Retired declarations: `@retired("…")`

**Status:** proposed 2026-11-30. Grammar both sides parse, so it is item 20 of the [frontend review brief](frontend-review-2026-11-27.md). Building waits for an answer or one working day (from 2026-12-01).
**Owner:** backend and AI (Mac session).
**Roadmap:** E4c-2 in [backend-ai-roadmap](../backend-ai-roadmap.md), for [embeddings](embedding-types.md#e4c-retiring-the-old-index-without-losing-a-guarantee).

## The problem

`std/rag`'s `rag_ingest`, `rag_search` and `rag_search_keywords` are replaced by typed tables with `Embedding<model>` columns and `nearest`, now that a `grounded` table keeps per-result provenance (E4c-1). The step before removing the old tools is to warn every program that still calls them and name the replacement.

Corvid has no way to say "this still works, but stop using it". A table column can be `retired`, but a tool, agent, prompt or action cannot. The checker could special-case three names, but every library has the same need: a package that renames a tool, an application that replaces an action. A special case would help the standard library only and hide the mechanism from everyone else.

## The design

```corvid
@retired("search a typed table instead: `Passage.nearest(fn (p) -> p.meaning, model.embed(query))`")
public tool rag_search(index_path: String, query: String, limit: Int) -> Result<List<RagChunkEnvelope>, String> uses rag_read

@retired("call `move_card`, which also checks the column's limit")
action move(card: Int, to: Column) -> Card requires member:
    return move_card(card, to)
```

- **One annotation, one word.** `@retired("why, and what to use instead")` on a `tool`, `agent`, `prompt` or `action`. `retired` is the word Corvid already uses for a column a table no longer has. The reason is required, because a retirement without a replacement leaves the reader stuck.
- **Each call is a warning, never an error.** A retired declaration still works. Every call names the declaration and its reason (`W0210 rag_search is retired: search a typed table instead: …`) at the call, so a program learns where to change and to what. A retired declaration calling another retired one is not warned, so a library can retire a family at once.
- **The `[rag]` setting in `corvid.toml`** gets the same warning when the program loads it, naming the typed-table pattern. It is configuration, not a declaration, so it is warned by the configuration loader with the same wording.
- **Removing is a separate step.** E4c-3 deletes the old tools one release later; this slice only warns.

Grammar: `tool_decl` gains the leading `annotation*` that `agent_decl` and `action_decl` already have, and `prompt_decl` gains it too. `@retired` takes one string, which `dimension_value` already allows (embedding types E1). No new production beyond annotations on tools and prompts.

## Across the tiers

- **Backend:** the compiler warns at every call, in every module, including calls through a package.
- **Frontend:** the application contract marks a retired action with its reason (`"retired": "…"`), and the TypeScript client writes it as a `/** @deprecated … */` comment, so an editor strikes through the call in UI code. A page can show the reason beside a retired action's button.
- **AI:** an assistant offered a retired action receives the reason in the action's description, so it prefers the replacement. A coding AI asking the compiler what calls a retired declaration gets every call site from the same warnings.

## Alternatives considered

- **Special-case the three tool names in the checker.** Least work, but hidden: no library or application could retire anything, and the next retirement would add more special cases.
- **`@deprecated`**, the Python and TypeScript word. Familiar, but Corvid already says `retired` for a column a table no longer has; one idea gets one word.
- **A comment convention** (`# retired: …`). Nothing checks it, so no caller is told.
- **An error after a date** (`@retired("…", until: 2027-01-01)`). Dates in source make a build fail on a day nobody changed anything; removal is its own reviewed step (E4c-3).

## Steps

- [x] RD-1. `@retired("…")` on tools, agents, prompts and actions; a warning at each call naming the reason; `std/rag`'s three tools retired with the typed-table pattern. Done 2026-12-01, after frontend agreed (item 20).
  - One change from the plan: the `[rag]` setting is not warned on its own. It configures only the retired tools, so every program it affects is already warned at each call, with the replacement; a second warning would say the same thing. It is removed with the tools (E4c-3).
  - A call is warned in the file and through an import, `use` or qualified, at one place each: `check_call` for local declarations and `check_imported_decl_call` for imported ones.
- [x] RD-2 (2026-12-01). The contract's optional `retired` string on actions (frontend's choice: a reason can describe a migration that one replacement name cannot), the TypeScript client's `@deprecated` comment, and the reason in an assistant's action description.

## Not in scope

- Retiring a type, a field or a table: a column already has `retired`, and a type's retirement is a migration question of its own.
- Removing anything: E4c-3, one release after RD-1.
