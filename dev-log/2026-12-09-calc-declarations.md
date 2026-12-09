### `calc` declares a function that only computes (pure functions as a headline, Phase 1, slice 1)

**What ships.** `calc name(params) -> Type:` declares what `fn name(params) -> Type:` declared: a pure function. `public calc` and `public(package) calc` work as the `fn` forms did. `fn` still compiles in this release and reports the warning `W0211`, "`fn` is now `calc`: write `calc name`", at the keyword. Messages that name the keyword say `calc` ("`calc helper` must be effect-free ..."), whichever way the function was declared. Design and alternatives: [the phase proposal](../docs/proposals/calc-and-lambdas.md).

**`calc` is a keyword only where a declaration starts.** The parser recognises a line beginning `calc IDENT (`, after any visibility, the way it already recognises `action IDENT (`. Everywhere else `calc` is an ordinary name: a local, a parameter, a field, and a function can all be called `calc`. Reserving the word would have broken programs that use it.

**How.** The parser records where a declaration says `fn` (`FnDecl::deprecated_fn`); the checker turns that into the warning. Nothing else distinguishes the spellings, so every later stage is unchanged. The grammar reference states `calc_decl` and lists the old form once under "Deprecated spellings", each with parse evidence in the drift test. The language server's completion and the VS Code grammar say `calc`.

**Three tiers.** No behaviour changes on any tier in this slice. The browser tier parses the same grammar, so it accepts `calc` with no separate work.

**Proof.** `crates/corvid-driver/tests/calc_declarations.rs`: both spellings declare the same function; `fn` warns once per declaration, at the keyword, and `calc` does not; `calc` is still a name for a field, a parameter, a local and a function; a calc that calls a prompt is refused with the new wording for both spellings; a `public calc` and a `public(package) calc` are imported and called.

**Not in this slice.** Lambdas without a keyword (slice 2). The keyword in a Python import's signatures, split out of this slice into its own pull request. `corvid fmt`'s rewrite (slice 3). Converting the repository's own `fn` declarations (slice 4): until then the repository's programs compile with the warning.

**Not checked.** A calc on native code has no test of its own in this slice; the spelling does not reach code generation. Hover and rename in the language server were not changed, since they do not print the keyword.
