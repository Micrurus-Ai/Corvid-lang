### A line indented by the wrong amount is told so

**Why.** An AI tester on 0.2.4 indented a line two spaces further than its block and read `unexpected end of input`, then an error about a top-level declaration on the line after. Neither mentioned indentation. A line indented by too little read `dedent does not match any outer indent level`, which is the lexer talking to itself (readiness item 189, issue #742).

**What this change does.**

- A line indented further than the one above it, where no block starts, is one error at that line: "this line is indented further than the line above it, and no block starts there; a block starts only after a line that ends with `:`". Its lines are then read as part of the block they are in, so nothing is reported after it on their account. It is a new error, `E0061`.
- A line indented by less than its block, by an amount no block around it has, is told its own indentation and the two it falls between: "this line is indented by 2 spaces, which matches no block around it; line it up with the block indented by 4 spaces, or with the one indented by 0 spaces". The code stays `E0005`.

**Alternatives.** Guessing which block was meant and reading on: a wrong guess gives a program that means something else, with no error. Refusing and naming both is right.

**Tested.** Four new tests in `crates/corvid-syntax/tests/wrong_indentation.rs`: too far gives one error, at that line, with that sentence and code, and nothing after; too little gives the numbers; a nested block names the nearest two; a well indented program has no error. The whole syntax crate passes (288). The error reference was written again from the code. `corvid check` run by hand on three programs, and read. On Linux.

**Not tested.** A declaration at the top level indented by mistake, which this does not change. The playground's checker in a browser, which uses the same code.

**Both tiers.** What the compiler says about source, before any program runs.
