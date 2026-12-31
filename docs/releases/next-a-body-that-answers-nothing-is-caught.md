# A body that answers nothing is caught

## What breaks next

**W0217: a body that returns a value on some paths and can reach its end on another.** A call that takes the other path stops the program. Add a `return` there. It compiles for now and stops compiling in a release on or after 2027-06-30.

## What stopped compiling

**E0276: a body that says it returns a value and has no `return`.** Every call of it was handed nothing and stopped the program. The usual cause is a last line that is the answer: write `return` before it.

## Fixed

- **The playground shows a line it cannot read alone, as `corvid check` does.** It also showed errors that only followed from that line, such as an unknown name for a declaration that did not parse.
