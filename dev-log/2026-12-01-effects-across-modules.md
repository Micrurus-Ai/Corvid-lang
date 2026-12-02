### An agent's effect constraints hold across modules

The effect analysis behind an agent's constraints (`@trust`, `@reversible`, data and custom dimensions) walked the agent's body and collected the effects of each tool, prompt and agent it called, but only in the same file. A call into another `.cor` module, through a `use` name or `alias.name`, was dropped. So an `@trust(autonomous)` agent that called a tool needing a person compiled, as long as the tool was imported. The same program with the tool declared in the file was refused. The cost analysis behind `@budget` already followed imports (`CostImports`); the effect analysis did not.

Found while fixing the REPL's `effects:` line, which reads the same analysis.

**Now:**
- **`analyze_effects_with_imports`** follows each imported call. A tool's or prompt's effect row, or an imported agent's whole body (and the agents and imports it reaches), is read in its own module, with that module's effect registry. So a private effect a public tool uses still counts, which a lookup by name in the caller's registry would miss, since only public effects join it.
- **`EffectRegistry::layer_effects`** applies those effects to the caller's profile with the caller's composition rules, exactly as `compose` does for local effects. It does not merge whole profiles, so a callee's dimension defaults are not added.
- **The checker** analyses with the program's modules, so every constraint violation it reports now covers imported calls. `analyze_effects` without imports stays, for callers with a single file.
- **Every `.cor` import source** counts (local, remote and package), not Python or model imports, which are costed separately.

**Proof:** `crates/corvid-driver/tests/effects_across_modules.rs`:
- an `@trust(autonomous)` agent is refused for a `human_required` tool declared locally, imported through `use`, imported through an alias, and reached through an imported agent;
- an imported tool within the constraint still compiles.
