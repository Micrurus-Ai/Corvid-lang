# A reserved word used as a name is one error that offers another name

2026-12-19. Market readiness item 213, found by the AI testers on the first test release of 0.2.6.

## Why

A tester named a table's column and an action's parameter `tool`. `corvid check` answered with a hint to "write a name such as `reviewer`", errors that followed from the one mistake, and two "never uses its parameter" warnings for parameters that are used. `propose` did the same.

Before, on `main`, for a small tool shed (a `Loan` table with a `tool` column, `lend(tool, borrower)`, `row.tool = name`, and `describe(loan, prefix)` returning `prefix + loan.tool + loan.borrower`):

```
[W0214] warning: `describe` never uses its parameter `loan`
[W0214] warning: `describe` never uses its parameter `prefix`
[E0056] error: found the keyword `tool`, expected a name; `tool` is a word of the language, so choose another
 7 │     tool: String where not_blank
   │ Help: write a name such as `reviewer` here
[E0056] error: found the keyword `tool`, expected a name; ...      (line 10, the parameter)
[E0056] error: found the keyword `tool`, expected a name; ...      (line 15, `row.tool`)
[E0056] error: found the keyword `tool`, expected a name; ...      (line 19, `loan.tool`)
[E0054] error: block is empty (use `pass` for an intentional no-op)
```

A local named `tool` gave "found the keyword `tool`, expected an expression" twice and a false "block is empty".

## What changed

After, for the same file:

```
[E0056] error: `tool` is a word the language keeps for itself, so it cannot be a name here
 7 │     tool: String where not_blank
   │ Help: use another name, such as `tool_name`: write `tool_name` here and wherever this name is used
```

and the same error at lines 10, 11, 15 and 19: each place the word stands as a name. No "block is empty", no warning. A local named `tool` gives that error where it is bound and where it is read, and an undefined name in another agent of the same file is still shown.

**The parser reads on with the word as the name.** `expect_ident` (every place a name is read), a value position (`return tool`) and a binding (`tool = 1`) report the word once and carry on as if it were a name. So the declaration is read whole: its other fields and parameters are known, and nothing downstream reports them missing. This changes no accepted program: the error is always reported.

**Only where the line reads as a name.** A keyword is read as a name when what follows it can follow a name (`:`, `,`, `=`, `.`, `)`, the end of the line, or `in`). A keyword followed by another word or a literal (`type if broken:`) is some other mistake; it gets the same words and the old recovery, so it is still one error.

**The code stays `E0056`.** The stability page says a code keeps its meaning, and this is the same error, a token where a name was expected, said for one case. `ParseErrorKind::ReservedWordAsName` shares the arm of `UnexpectedToken` in `code()`, so the error reference is unchanged. The alternatives were a new code (changes the code users already see for this mistake) and matching on the text of `expected` (what the old hint did; a kind is the honest way to carry the word).

**One rule for the name offered:** the word with `_name` after it. A test runs every keyword through it and holds that the name offered is not reserved; if `_name` ever makes a keyword, `the_` goes in front.

**Warnings follow the rule errors already follow.** `warnings_beside_syntax_errors` drops a warning that lies in, or names, a declaration holding a syntax error, using the same `broken_declarations` as `syntax_errors_alone` (#830). With the parser reading on, the tester's two warnings no longer arise at all; the rule is for the lines that still cannot be read (`total = first + second +`), where a parameter read only on that line looked unused.

**The list.** The grammar reference's list of reserved words had fallen behind the lexer (`elif` and `nothing` were missing). It is now the lexer's table in order, the book's syntax chapter carries the same list where identifiers are introduced, and `the_reserved_words_a_reader_is_given_are_the_lexers_keywords` holds both to `TokKind::KEYWORDS`.

## Found and not fixed

- A keyword that starts a statement (`if`, `for`, `return`, `approve`, and so on) used as a local's name still goes to that statement's parser and gets its error, not this one. Filed as readiness item 213a.
- `syntax_errors_alone` drops an error by its position in the root file's text without looking at which file the error is in, so an imported module's error whose offset happens to fall inside a broken declaration of the root file would be dropped. Not seen happening. Filed as readiness item 213b.
- Worktrees that share one cargo target directory can be handed each other's builds: after another worktree built, `cargo build` here called the syntax crate fresh and linked the other worktree's copy, so the first "after" run printed the old words. Touching the changed sources forced the rebuild. Reported so the practice page can say so.

## Tested

On Linux (WSL), after forcing a rebuild from this worktree:

- `corvid-syntax`, all tests. New: `every_reserved_word_as_a_field_name_is_one_error_and_the_field_is_read` (all keywords: one error, its words, its hint, a name offered that is not reserved, the field kept), `a_reserved_word_as_a_parameter_and_a_local_is_read_as_the_name`, `a_reserved_word_followed_by_a_word_is_one_error`, `a_number_where_a_name_goes_is_not_called_a_reserved_word`, and the list test above. Three older tests were updated to the new words; `a_bad_role_keeps_the_identity_block` now keeps the role named `agent` too.
- `corvid-driver`: its unit tests (the error reference still matches, and its hint test holds the new hint) and `syntax_errors_stand_alone`, with four new tests: one error per place with its words and hint and no warning; the same for `propose`; an undefined name and an unused parameter in another declaration still shown; no unused warning from a declaration that did not parse.
- The four driver tests were run against the code before the fix and failed there. Three failed for the reason they hold. The fourth was then rewritten (its functions were not called, so nothing was warned about either way); its "before" is the old binary's output on the same program: three warnings, two of them false.
- `corvid check` by hand on five small programs, before and after, as quoted above.
- `cargo check --workspace --all-targets`.

## Not tested

- The command's own test files, the language server and the other crates' tests: not run here; CI runs them.
- macOS and Windows.
- A reserved word as a name in every one of the 150 places a name is read: the tests cover a field, a column, a parameter, a local, a field access, an argument and a role.
