# 2026-12-23: A native refusal in a declaration names its file, in a program of several files

**What was wrong.** `corvid build` refuses what native code does not build yet, naming the agent and the line. Since #1209, a refusal inside an imported module's agent names that module's file. But a refusal in a type, tool or prompt declaration (a grounded number in a field, for instance) named no place once the program imported a module. The IR recorded the file of each imported agent and not of each declaration, and a span alone cannot say which file it counts from. A grounded use in a body named no agent either, for the same reason (readiness item 298).

**What shipped.**
- `IrFile::declaration_sources` records, by name, the file of each type, tool and prompt from an imported module. A name declared in more than one file is recorded as unknown, so no place is given, never a wrong one. Declaration ids could not be used as the key: each file numbers its own from zero.
- The grounded-number and grounded-`Option` checks return a `GroundedUse`: the words, the span, and the declaration or agent the use is written in. The refusal records that holder; `NativeRefusal::location` reads the agent's file from `agent_sources` and a declaration's from `declaration_sources`.
- An uncertain value in JSON, refused before with no span at all, is now placed: in its type's file, at its route's line, or at its action's agent and line. A route is always in the program's own file, because no module declares a server.
- The guess that found an agent by whether its span held the use's span, used only in a program of one file, is gone.

**Tests.**
- `a_refused_declaration_in_a_program_of_several_files_names_its_file_and_line`:
  - a grounded number in a module's type field is refused with `(lib/shapes.cor line 4)`;
  - a grounded use in the root file's body, with a module imported, names `main` and its line;
  - an uncertain value in a module's type is placed in the module;
  - a type name declared in both files gives no place.
- `a_refusal_of_an_actions_json_names_its_line` (it held that such a refusal names no place).
- `grounded_refusal_location` now also checks the holder.
- The `native_ability` unit tests (64) and `build_names_the_line_of_a_grounded_use` pass.
