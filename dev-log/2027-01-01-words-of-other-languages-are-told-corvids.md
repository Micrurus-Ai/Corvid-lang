# Words of other languages are told Corvid's

About sixty lines that someone from Python, TypeScript or Rust types first were tried on the build of 31 December. Most were answered with what the parser was looking for: `let x = 1` with "expected end of line", `class Point:` with a list of thirteen other words, `add(a=1)` with "unclosed `(`", `null` with "undefined name" and no more.

**Decision: a list, asked where each is met.** `another_language.rs` holds the words and marks the parser meets, and `expected_words.rs` the names that are not declared, beside the table of types there was already. A line is told once: where the rest can be read as it is meant, it is (`let x = 1`, `await f()`, `a || b`), so nothing after it is blamed.

**No word is reserved by this.** `print`, `class` and `let` are still names a program may use; each is seen only where nothing of Corvid's could stand.

**Held by what it suggests.** One program in the test uses each form a message gives, and a form that is not in it fails the test, so a message cannot suggest a line that does not compile.

**Left:** `"hi {name}"` in an ordinary text is the text as it is written, braces and all, and says nothing. It may be meant, as in JSON, so it would start as a warning.

**Tested.** On Linux: twenty-seven lines, blocks and declarations and seven marks and names, each with its message; the one-line ones with no second error; every form the messages give, compiled; twenty of the words used as names. The parser, the resolver, the checker, the language server, the playground's checker and every snippet of the book. **Not tested:** how the editor draws them, and what a block such as `try:` or `class` says after its first error, which may still be more than one.
