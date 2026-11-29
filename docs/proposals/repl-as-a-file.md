# The REPL compiles its session as a file

**Status:** proposal, 2026-11-28. No grammar.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** [first-hour audit](first-hour-audit-results.md) stumble 8. The tour is the first hour's step 6, and 11 of its topics stop at the REPL.

## The problem

The REPL builds each turn's program from declarations parsed separately, then resolves, type-checks and runs them with the single-file pipeline. Two things follow:

- **No imports.** Imported names never resolve, so the REPL refuses `import` ("imports are not supported in `corvid repl` yet"). Eleven tour topics use `import "std:..."`: file-io, replay-safe-secrets, secrets, provenance-cache, governed-retrieval, mcp, deterministic-time, json, tables, sqlite and application-surface. Each stops at its first imported name.
- **Spans that collide.** Every turn's spans start again at zero, so anything keyed by span can read another turn's facts. One such bug was fixed on 2026-11-28 (an action's `by: Caller` counted as an input); the shape invites more.

Both come from one cause: the REPL is a second pipeline beside the file pipeline.

## The design

The REPL keeps its session as **source text**: the accepted declarations in order, imports first. Each turn appends the new input to that text and compiles the whole session through the driver's file pipeline (`compile_to_ir_with_config_at_path`), as `corvid run` compiles a file. The session path is a file name in the working directory, so `import "./module"` resolves where the person is, and `import "std:..."` resolves as in any project.

- **Imports work as in a file,** through the same module graph, `use` and `alias.name`, with the same errors.
- **Spans are one file's,** so nothing keyed by span can collide.
- **A redefinition** replaces the earlier declaration's text in the session, as editing the file would. The REPL names what it affected, as it does today, from the driver's resolved file.
- **Expressions and statements** still run in a synthetic entry agent that closes over the session's locals. That agent is compiled as part of the session text, so it sees imports and declarations exactly as code in the file would.
- **A turn that fails to compile leaves the session as it was.** Its diagnostics print with the turn's own lines, by offsetting the session spans back to the input.

## Three tiers

- **Backend:** one pipeline instead of two. A language feature added to files works at the REPL with no REPL-specific code.
- **Frontend:** the tour's application topics, with UI imports, play to the end.
- **AI:** an assistant or tutorial that drives the REPL sees the same errors a file would give.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Teach the REPL's own resolver the module graph | It keeps two pipelines, and imports would be one more thing to copy and keep in step. |
| Play tours by compiling the topic as a file and skipping the REPL | The tour's point is an interactive session the person continues typing in. It would also leave the REPL itself unable to import. |
| Support only `std:` imports | Narrows a general mechanism for no gain, since the file pipeline already handles both. |

## Slices

- [ ] RF-1. Keep the session as source text and compile declaration turns through the file pipeline, with imports. Redefinition replaces text. Every tour topic plays to the end, guarded by `tour_plays.rs` playing all of them.
- [ ] RF-2. Expression and statement turns through the same compiled session, with locals carried between turns as today.
- [ ] RF-3. Diagnostics shown with the turn's own lines, and a test for an error in a later turn.

## Non-scope

- Changing what the REPL prints for a successful turn.
- Hot-reloading imported modules that change on disk during a session.
