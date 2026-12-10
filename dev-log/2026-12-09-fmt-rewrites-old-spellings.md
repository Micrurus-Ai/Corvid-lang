### `corvid fmt` rewrites `fn` to its new spellings (pure functions as a headline, Phase 1, slice 3)

**What ships.** `corvid fmt` rewrites the two spellings this release deprecated and nothing else about a program:

- `fn name(...)` at a declaration becomes `calc name(...)`, with any `public` or `public(package)` kept;
- `fn (x) -> e` becomes `x -> e`; any other parameter list keeps its parentheses (`fn (a, b) -> e` becomes `(a, b) -> e`);
- where a bare lambda would read two ways (an arm's result, a guard, an `else` value, the body of another lambda) the rewrite adds the parentheses.

A Python import's signatures (`fn floor(x: Float) -> Int`, indented under the import) are left alone: they are not calcs. `corvid fmt --check` reports a file with an old spelling as needing formatting.

**Every rewrite is proved.** The formatter refuses any change that alters a file's tokens. A respelling alters them by design, so it has its own proof: the rewritten text must parse to the same syntax tree as the original, with positions and the "written the old way" marks left out. If it does not, the file is left as it is and the command says so. Spacing is then formatted as for any file, under the existing token check.

**Found by trying it on the repository.** Before opening this, the rewrite was run on a copy of every tracked `.cor` file (324; 31 use an old spelling). Four example apps were refused: for UI code the parser names a helper by the offset it was written at (`__browser_record_800_ui`), and `calc` is two characters longer than `fn`, so the names moved. That is a position, and the comparison now leaves digits out of such names. After the fix all 31 rewrite to the same program and none is refused. One `fn` remains, inside a message string in `std/rag.cor`, which only a person can judge.

**Three tiers.** No behaviour changes; the same rewrite serves UI, backend and AI code, since they are one grammar.

**Proof.** Six unit tests in `crates/corvid-cli/src/fmt_cmd/old_spellings.rs` (declarations with each visibility; each lambda form; the parenthesis cases; a Python signature and the new spellings untouched, and a second run changing nothing; offset-named helpers compared without the offset; a rewrite that cannot be placed is refused or is the same program) and the formatter's command test, whose module now comes out as `public calc`.

**Not in this slice.** Running it over the repository and the documentation's code blocks (slice 4). The keyword in Python signatures.

**Not checked.** A file with `\r\n` line endings and an old lambda together; the command test covers `\r\n` with a declaration only.
