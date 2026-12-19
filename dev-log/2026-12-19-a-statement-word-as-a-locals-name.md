# A word that starts a statement, used as a local's name, is told it is reserved

Readiness item 213a, left over from the reserved-word work of the same day.

## What was wrong

`if = 3`, `for = xs` or `approve = true` went to the parser of the statement the word starts, and got that statement's error ("expected an expression"), where every other reserved word used as a name is told it is reserved and offered another name.

## What changed

`parse_stmt` looks first for a reserved word followed by `=`, or by `:` and a type's name. No statement starts that way, so the line is read as the binding it was meant to be: one error at the name, in the reserved word's own terms, and the lines after it are read.

## Tested

- `a_word_that_starts_a_statement_as_a_locals_name_is_told_it_is_reserved`: each of `if`, `for`, `while`, `approve`, `return`, `yield`, `break`, `continue`, `pass`, as `word = 3` and `word: Int = 3`. It failed before the change and passes after.
- `a_statement_word_followed_by_its_statement_is_not_read_as_a_name`: the statements themselves still parse with no error.
- The parser crate's unit tests: 279 passed.

## Not tested

- The message as `corvid check` prints it for these lines; the error kind is the one the earlier work's tests hold the words of.
- No other crate's tests were run; the change is inside the statement parser.
