### `return` in a match arm and setup after an assertion say the rule (market readiness 20)

**Why.** Three things a newcomer writes in the first hour were refused with messages that named a token and nothing else:

- `Circle(r) -> return r * r` gave "unexpected token `KwReturn`, expected an expression", then an error for each line after it: the next arm, the block, the next declaration. Nine errors for one mistake in the review's program.
- An arm with an indented block gave "unexpected end of input" three times.
- A line of setup after a test's first `assert` gave "expected only `assert ...` lines after the first test assertion".

**What changed.** Three parser errors with their own codes, each said once:

- `E0058`: a match arm gives a value, so it cannot start with `return`; write `return match ...:` and give each arm its value.
- `E0059`: a match arm is one expression after `->`, and a block of statements is not supported yet; put the statements in a `calc` or an `agent` and call it from the arm.
- `E0060`: every line after the first `assert` of this test must be an assertion, and setup between assertions is not supported yet; move the line above the first `assert`, or start another test.

**Recovery.** The rest of the file is still checked after a parse error, so each refusal leaves a tree the checker has nothing more to say about. `-> return x` is read as `-> x`. A block arm is read as a block and stands as the value its last `return` or closing expression gives. A misplaced setup line is kept with the setup, where the message says to move it.

**Design.** The roadmap item offered two ways: allow both, or explain the rule. Allowing them is two language changes with design choices (a block as an arm's value on both tiers; ordered test bodies through the test and eval runners and scoring), so each needs a proposal and is filed as 20a and 20b. This slice removes the confusion now. Both messages say "not supported yet", so the narrowing is stated where the user reads it.

**Found.** A block arm that binds its own names can still leave an "undefined name" after the refusal, because the stand-in value may use one. It is noted in the code; 20a removes the case.

**Three tiers.** Nothing tier-specific: the parser is shared, so `corvid check`, the editor and the playground show the same messages.

**Tested.** Three driver tests: each program gives exactly the expected refusals and no others, and the program the message tells you to write compiles. The two that depend on recovery failed before the recovery was right (extra "undefined name" and type errors), which is how it was found. Not run against the parser before the change; the old messages are quoted from a run of the built CLI.
