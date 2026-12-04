# 2026-12-02: The REPL keeps a function that calls a declaration

**What shipped (RC-1, [proposal](../docs/proposals/repl-functions-that-call-declarations.md)).**
- **Carried as its source.** A lambda bound at the prompt that calls a tool, prompt, agent or other declaration (`welcome = fn (name: String) -> greet(name)`) is kept between turns. Before, it was dropped after one turn.
- **Declared again each turn.** Each later turn declares it again before the person's input runs, so that turn's effect, approval and cost checks see its calls.
- **Captured values are frozen.** The values the function read when it was made are carried as hidden parameters, so rebinding them later changes nothing it sees.
- **What it captured is what its body reads** (`carried_function::captured`), not the snapshot of every local in scope a closure keeps.
- **Errors show in the function's own text.** A carried function that no longer fits the session, because a declaration it calls changed or a tool it calls became `dangerous`, is refused in the turn that uses it, under `<carried `name`>`.
- **`:locals` marks it** "carried as its source".
- **Tests:**
  - a call on a later turn;
  - frozen captures;
  - rebinding replaces it;
  - a changed declaration shown in the carried text;
  - a tool that became `dangerous` refused;
  - a function that is not a lambda binding is still not kept, and says why.

**Decisions.**
- **Re-declare from source, not an effect row in the function type.** An effect row would be a shared-grammar change, and it would not fix the closure naming declarations by the IDs of the compile that made it.
- **Captured values are frozen, not late-bound**, so a function behaves as it did when the person saw it work.

**Filed.** A function capturing another source-carried function, and a function held in a record or list, are refused by name (roadmap). A REPL turn holds one statement, so "two functions bound in one turn" cannot arise. The narrower capture check matters for re-declaration, not as a separate fix.
