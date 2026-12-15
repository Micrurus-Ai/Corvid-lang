### An unknown method names the one meant

**Why.** Market readiness item 138, found writing the board's composer: `cards.len()` was refused with "`List<Card>` has no method `len`" and a hint about `extend`. The method is `length`. The checker already suggested a misspelling (`lenght`), but only within two edits, and `len` is three from `length`.

**What this change does.**
- The suggestion for a builtin method is found three ways, in order: a misspelling (unchanged); the name another language gives the method (`len`, `count`, `push`, `includes`, `toUpperCase`, `strip`, `reduce`, `unwrap` and about forty more, read without underscores and in lower case); and the one builtin the name begins, as `starts` begins `starts_with`, when it is at least three characters and begins no other.
- A declared type's own methods (`extend`) are searched for a misspelling too. Before, a declared type never got a suggestion.
- Only a method the receiver has is ever named: `3.len()` is not pointed at `length`.

**Decisions.**
- A table of names, not a wider edit distance. Three edits would match unrelated short names; the table says exactly what was meant.
- The names are suggested, never accepted. One obvious way: `length` stays the only spelling.
- Where a foreign name could mean two methods (`has` on a list or a map), the first the receiver has is named.

**Using all three tiers.** Nothing tier-specific: the checker's message is the same wherever the call is written, on a page, in an action or in an agent. An assistant writing Corvid from Python habit gets the same pointer a person does.

**Tested.** A new checker test: `len`, `count`, `push`, `includes` and `reduce` on a list; `len`, `toUpperCase`, `strip` and `starts` on text; `len` on an `Int` names nothing; a misspelled declared method names the declared one. It fails before the change on its first line. The checker's 596 tests and the driver's builtin-method tests pass.

**Not tested.** The language server's display of the hint, which reads the same message.
