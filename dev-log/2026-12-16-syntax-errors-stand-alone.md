### Syntax errors stand alone

**Why.** Testers saw one mistake reported twice (readiness item 177). A rule that does not exist on a table's column (`where range(1, 30)`) also gave "wrong number of arguments to `Loan.add`" at the line that adds a row. An action with no `requires` also gave "undefined name" where it is called. The second error is at a line that is not wrong, and it goes when the first is fixed.

**What changed.** A file with a syntax error is told about its syntax errors and nothing after them. Each of the driver's six front ends (check, compile to run, compile to the contract, with and without a path) calls one function, `pipeline::syntax_errors_alone`, before it asks whether there are errors. A file that parses keeps every error, as before, and every syntax error of a file is still shown. Warnings are untouched.

**Why this rule.** A declaration that does not parse is left out of the program, so the checks that run next report its uses as undefined names, wrong argument counts and unknown fields. They cannot tell a use of a broken declaration from a real mistake.

**Alternatives.**
- *Hide only the errors that touch the broken declaration.* It would keep unrelated errors visible while a file has a syntax error. The parser does not record which declarations it recovered from, and the columns a broken table lost are not known to the checker. It is the stronger form and is filed on the list.
- *Leave it.* Two testers were sent to a line that was right.

**What a person gives up.** While a file has a syntax error, its other errors are not shown until the syntax is fixed, in the terminal and in an editor. Compilers a developer already uses do the same.

**Tested.** A new test file in the driver: the two programs above give the one syntax error, by `corvid check`'s path and by the path that compiles a program to run; a file that parses keeps both of its errors; two syntax errors are both shown. With the driver's unit tests and the test that compiles every example in the docs, 295 tests pass on Linux. Before the change `corvid check` gave two errors for each program.

**Not tested.** The driver's other 150 test files and the command's tests were not run here (they do not fit on this machine's disk in one build); CI runs them, and a test that expected a later error beside a syntax error would fail there. An editor was not driven.

**Both tiers.** Compiler messages, the same for a program run or built.
