### A parse error names words as the source spells them, and one mistake is one error

**Why.** The approval part of the outsider dry run (market readiness item 64). A help desk has agents, so its roles were `agent` and `manager`. The compiler answered with six errors. The first was "unexpected token `KwAgent`, expected an identifier": the parser's own name for the word, and no hint that the name was the problem. The other five were false. The identity block was reported missing, the approval policy invalid twice, and `traces:` not declared.

**What was weak, and what changed.**
- *Tokens were named by their Rust names.* Every keyword, bracket and line end in an error was the token type's debug text (`KwAgent`, `LParen`, `Newline`, `Dedent`). A token is now named as the source spells it: "the keyword `agent`", "`(`", "the end of the line", "the end of the block", "the name `manager`", "the number `7`".
- *A keyword where a name goes did not say so.* It now reads "found the keyword `agent`, expected a name; `agent` is a word of the language, so choose another".
- *The message wrapped everything in backticks.* "unexpected token `identifier `manager``" is now "found the name `manager`, expected ...".
- *The keyword table was one-way.* `TokKind::keyword_from` was a match from text to token. The table is now written once in a macro that gives both `keyword_from` and `keyword_text`, so naming a keyword cannot drift from reading one.
- *Recovery stopped at any word that can start a declaration.* After an error the parser skipped to the next `agent`, `tool`, `type`, `@` and so on. Such a word inside the broken declaration restarted parsing in the middle of it, and a declaration starting with a contextual word (`traces`, `database`, `table`) was skipped and then reported missing. Recovery now skips to the next line at the top level, by indentation.
- *An error found after an item's last line skipped the next thing too.* A `provisioning:` with no `tenant:` is reported once its block has ended, with the parser already at the next line. Recovery then skipped that line as well, which was the end of the `identity` block. Recovery is now told where the broken item began, and skips nothing when the parser has moved on and is already at a line start. Found while testing the next item, after this pull request was open.
- *One bad item lost its whole block.* An item of an `identity` block that failed was skipped to the end of its line, so the lines nested under it were read as items and reported. An item is now skipped with its nested lines, and a role that does not parse is reported while the other roles stay declared, so the block still exists for the checks after it.

**Decisions.**
- *"found ..., expected ..."* reads as a sentence with every description the parser already had, including the hand-written ones ("found `hosts: x`, expected ...").
- *Two mistakes are still two errors.* A type with two fields named by keywords reports both. Only the false follow-on errors are gone.
- *Scope of the block recovery.* The whole-item skip is applied to the `identity` block, where it was found. Other blocks with nested items (`server`, `connector`, `schedule`) keep their own recovery; none was shown to cascade, and each needs its own test before it changes.
- Three tiers: a parse error is read by a person in the terminal, by the editor through the language server, and by a coding assistant asking the compiler what is wrong. All three now get the source's words.

**Proof.**
- `an_unexpected_token_is_named_as_it_is_written`: a keyword as a name, a number as a name, a missing `:`, and no internal token name in several other errors.
- `a_broken_declaration_is_one_error_and_the_rest_is_read`: two real mistakes are two errors, and the `traces`, `type` and `agent` after them are read.
- `a_bad_role_keeps_the_identity_block`: one error, the block still declared with its other role, and `traces: none` after it read.
- `an_item_that_fails_at_its_end_keeps_the_identity_block`: a `provisioning:` with no `tenant:` is one error, with the block and what follows it kept.
- `every_keyword_reads_back_as_its_own_text`.
- The trial program with a role named `agent`: six errors before, one after.
- The parser, checker, resolver, editor and REPL tests, the driver's own tests (with the error reference), and the book's snippet tests pass.

**Not tested here.** The new tests were not run against the old parser; the six errors were seen with the CLI built before the change, and the one error with the CLI built after. The full workspace suite was not run locally.
