### Warnings in the editor, float exponents, and a closure check that was never read

Three small things the old `corvid/local-workspace-2026-11-21` snapshot had and `main` did not, brought over at the owner's request. Each is its own commit.

**1. A compiler warning reaches the editor.** The compiler returns warnings beside errors and `corvid check` prints both; the language server sent only the errors, so a warning such as `W0280` (a `schedule` that a plain `corvid run` does not start) was invisible while editing. It is now a diagnostic of warning severity with its code. A warning from an imported file is shown on that file, as an error is.

**2. `3e-4` and `1.25E+2` are float literals.** The grammar reference has said so; the lexer stopped at the digits, so `1e9` was a syntax error. The code now matches the reference: `e` or `E`, an optional sign and at least one digit. An `e` not followed by that is left alone, so nothing that lexed before lexes differently. A literal past the largest `Float` (`1e999`) is refused, never read as infinity. The checker's rule for a whole number too large for `Int` recognised one by the absence of a decimal point, which would have caught `1e9`; it now asks for digits only.

**3. A tier that runs no route bodies fails the contract-closure check.** `RuntimeCapabilities::route_execution` was declared and set and never read, so a tier with it off would have passed with every route unserved. No tier sets it off today; the check is there for the one that does.

**Three tiers.** The first is the frontend developer's editor seeing what the backend compiler knows. The other two have no cross-tier part.

**Proof.** `a_compiler_warning_reaches_the_editor_as_a_warning`; `lexes_float_exponents`, `a_float_literal_with_an_exponent_is_a_float` and the both-tier `float_literals_with_exponents`; `a_plain_route_is_a_gap_when_route_bodies_do_not_run`.

**Not checked.** The warning in a real editor; the test reads the diagnostics the server would send. An exponent literal in a `Decimal` slot or as a duration's count.
