# Compiler questions for coding AIs (B22, launch track step 6)

**Status:** built 2026-11-29 (CQ-1 to CQ-4). Proposed 2026-11-28. It adds a CLI command and an MCP server, no shared grammar, so it is built in its turn on the launch track without waiting for frontend review.
**Owner:** backend and AI (Claude Code, Windows session).
**Roadmap:** [launch track](../backend-ai-roadmap.md#v020-the-launch-launch-track-decided-by-the-owner-2026-11-28) step 6.

## The problem

A coding assistant working on a Python or TypeScript app learns the codebase by reading files and searching text. It guesses who calls a function, misses a caller in another layer, and finds out a change broke the frontend when a test fails, if one exists. The most common failure of AI-written changes is not bad code but code that is right locally and wrong somewhere the assistant never looked.

Corvid's compiler already knows the whole application across tiers: every screen, route, action, agent, prompt, table, effect, permission and cost, and which of them reach each other. The editor service answers "go to definition" and "find references". `corvid contract app --diff` already says what a change does to an app's published actions. A coding assistant cannot ask any of it.

## The design

```text
$ corvid mcp serve
```

`corvid mcp serve` runs a Model Context Protocol server over stdio for the project in the current directory. A coding assistant (Claude Code, Cursor, Copilot and others) adds it once, and then asks the compiler instead of guessing. Every tool is read-only, answers in typed JSON, and is computed by the same code the CLI and the editor use.

| Tool | Answers |
| --- | --- |
| `callers_of(name)` | Every place that calls an action, agent, prompt, tool or route, in every tier: screens, routes, agents, assistant exposure and tests, with file and line. |
| `impact_of_change()` | What the working tree's changes do to the app, against the last commit: actions whose inputs, results or permissions changed, every affected caller in each tier, and changes to the published contract that break a client. |
| `effects_of(name)` | An agent's or action's effect row, its approvals, and its worst-case cost under `@budget`. |
| `check()` | The project's diagnostics, with codes, spans and the compiler's hints. |
| `explain(code)` | The reference text of an error code. |
| `actions()` | Every action, with its inputs, result, permission, assistant exposure and conflict behavior. |

- **Read-only, always.** The server never writes a file, runs a program or calls a model. Changing code stays the assistant's job, done through its own tools where the person can see it.
- **One source.** `callers_of` uses the editor service's reference index; `impact_of_change` uses the contract diff; `effects_of` uses the checker's cost analysis. A second copy of any of them would drift, so none is written.
- **Nothing exposed by default** is a rule about the running app's actions and assistants. This server answers questions about source code the developer already gave the assistant, so it adds no new exposure. It reads only the project directory it was started in.

## Three tiers

- **Backend:** the compiler's knowledge becomes an API, built from the code paths that already produce it.
- **Frontend:** `callers_of` and `impact_of_change` include screens and forms, so an assistant changing an action sees the UI it breaks before it breaks it.
- **AI:** this is the coding AI half of the organizing principle: "a coding AI can ask the compiler what calls what and what a change breaks".

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Rely on the editor service (LSP) | Assistants do not speak LSP, and LSP has no "what does this change break" across tiers. MCP is what assistants call. |
| A JSON CLI command per question | Useful too, and each tool could also be `corvid query <tool>`; MCP is the one assistants discover on their own. |
| Let the server apply fixes | A tool that edits code behind the assistant's back hides changes from the person. Read-only keeps the person in control. |

## CQ-2 design: who calls it, in every tier

`callers_of(name)` answers with one entry per use. Each entry has:
- the **use**: `call`, `form` (`form_for`), `button` (`button_for`), `assistant exposure` (the action's `assistants:` line), `route handler`, or `mock` (a test file's `mock lookup(...)` or `mock ai.lookup(...)`, which replaces the tool or prompt while its tests run; added 2026-12-22);
- the **declaration that holds it**, by kind and name (`agent board_controls`, `route POST /cards/move`, `action archive_card`, `test moves_a_card`);
- the **file, line and column**.

It reads the editor service's resolved references (`corvid_lsp::navigation`), which resolve names exactly as go-to-definition does. To each reference it adds the declaration whose span contains it. It does this for the root module and every module the module graph loads, and a `use` or `alias.name` reference in another module resolves through `ResolvedModule.imports`, the same graph `@budget` and `corvid graph` follow. A name that is not a declaration is refused by name, with the closest matches.

Why the editor index and not the agent graph: the graph lists steps an entry point takes (tool, prompt and agent calls), but not a form or button that names an action, and those are the cross-tier callers this question is for.

## CQ-3 design: what a change does

`impact_of_change()` compares the working tree with the last commit in three parts:
- **What changed:** each declaration's written text, `@` annotations included (`corvid_driver::declaration_text`, shared with the REPL's source import), compared by kind and name in the entry file and every `.cor` file under the project that git lists as changed or new. Each declaration is `changed`, `added` or `removed`.
- **Who is affected:** `callers_of` for each, in the working tree.
- **What a client sees:** the contract diff (`corvid_abi::action_changes`) between the last commit's contract and the working tree's. The last commit's imported modules are read from the last commit too, through the module loader's source override.

The contract diff alone, as first planned, was not enough. The change this question is for (an action's input changes, and its callers no longer fit) is the one that stops the working tree compiling, and a program that does not compile has no contract. Comparing declaration text needs only a parse, and `callers_of` resolves names without type-checking, so the first two parts still answer. The third says it was skipped and why. The comparison lives in the driver and reads the base through a function, so it knows nothing of git; the MCP tool supplies `git show HEAD:<path>`.

## Slices

- [x] CQ-1. `corvid mcp serve` over stdio with `check`, `explain` and `actions`, tested with a recorded MCP session.
- [x] CQ-2. (With it, the invention-catalog entry, README row and `corvid tour` demo: the cross-tier answer is the invention.) `callers_of` across tiers, from the editor service's index, with a test that finds a screen, a route, an agent and an assistant exposure for one action.
- [x] CQ-3. `impact_of_change`, built 2026-11-29. [Design below](#cq-3-design-what-a-change-does). Planned at first: from the contract diff, with a test that changes an action's input and lists every affected caller.
- [x] CQ-4. `effects_of`, built 2026-11-29. It reads the graph `corvid graph` draws (`corvid_driver::agent_graph`), whose cost tree is the one `@budget` checks: the entry's effects and worst-case cost, each approval with the dangerous tool it guards and each dangerous call (walked through branches, loops and called agents), the action's route, permission and assistant offer, and the `@budget` as written. Planned at first: `effects_of` with the worst-case cost.

## Non-scope

- Answering questions about a deployed app's live data: that is an app's own assistant, through its declared actions.
- Writing code.
