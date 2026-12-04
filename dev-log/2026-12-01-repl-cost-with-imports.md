### The REPL's `:cost` charges what imported tools cost

`:cost` and the agent summary estimated an agent's worst case by type-checking the session alone, with the single-file checker and no imports. A call into an imported module's tool was costed as nothing: `:cost checkout` showed `charge_card` at $0.000 for a tool that charges $1.25.

**Now:** both estimate from the session compiled as a turn is, through the driver, with the project's `corvid.toml`. That gives the checker's types, the effects the imports declare, and the imported modules themselves, so a call into one is costed in its module, as `@budget` costs it (`session_source::cost_estimate`).

**Filed:** the agent summary's `effects:` line still reads effects with a single-file registry, so it leaves out effects an imported module declares.

**Proof:** `cost_charges_a_tool_imported_from_another_module` runs `corvid repl` in a directory with a `billing.cor` module, and sees `charge_card` at $1.250 under `:cost checkout`. The REPL's 25 tests pass.
