### A value chosen by a condition: `a if condition else b`

**Why.** Breadth-test finding 6: choosing one of two values took a four-line `match` on `true` and `false`, and `if` in a value position was a parse error that did not say what to write. A developer from Python or TypeScript reaches for this in the first hour.

**What changed.** `expr ::= or_expr ('if' or_expr 'else' expr)?`. The parser reads the form as the `match` it stands for, with a `true` arm and a `false` arm, so no later stage changed. Only the chosen side runs; the condition is a `Bool`; both sides have one type; `else` is required and chains.

**Decisions.** The spellings considered are in the [proposal](../docs/proposals/a-value-chosen-by-a-condition.md).
- *Python's spelling.* The surface is Python-flavored, it reads as a sentence, it matches `try a else b`, and it adds no keyword. `if c: a else: b` collides with the colon that opens a view's child list; `then` is a new word; `? :` is symbols and `?` is taken.
- *Read as a `match`, not a new kind of expression.* A new kind would be handled in some twenty places (checker, effects, cost, replay, two back ends, the editor), each a chance to drift.
- *One obvious way.* A two-way choice by a condition is `if ... else`; `match` is for cases. The chapter says so.

**Narrowing, found by the test.** Compiled code does not take a `match` inside a `match` arm, so a chain (`a if x else b if y else c`) runs on the interpreter: `corvid run` falls back and says so, `corvid build` refuses and names the line. The single form and the form inside a larger expression compile. Filed with the list update.

**Three tiers.** Backend: defaults and labels in one line inside pure `calc`s. Frontend: a view's text chosen in place. Assistant: nothing new is exposed.

**Tested.** Five tests run `corvid`: the condition picks the value; the side not chosen does not run (a division by zero that never happens); a chain and the form inside a larger expression; a missing `else`, two types and a non-`Bool` condition each refused; and one program run compiled, printing the same as the interpreter. The parser's tests, the grammar drift test and the docs examples pass.

**Not tested.** The editor's hover and completion inside the form. `corvid fmt` on a file that uses it was not run, though it works on tokens and does not rewrite expressions.
