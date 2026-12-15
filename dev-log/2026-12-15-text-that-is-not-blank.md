### Text that is not blank

**Why.** The third of the seven limits the owner asked to remove before private testing (market readiness item 131). `title: String where len_between(1, 80)` reads as "a real title" and accepts three spaces, because a space is a character. The second AI tester's first application stored a ticket whose name was blank.

**What this change does.**
- `not_blank` is a built-in rule: text with at least one character that is not white space. It stands alone, or beside a length in either order: `len_between(1, 80) and not_blank`.
- It works on a record's field, a variant's field, a table's column and a parameter, and is held wherever a value is made: in code, from a form, from a JSON body, from a model's answer and from an assistant's call. Blank text written in the source is refused before anything runs.
- A form's field carries it to the browser (`pattern`), and the application contract and an action's schema carry it too, from one pattern written once in `corvid-ast`. The server's check is the one that decides.
- The starter board's card title and two examples' text fields use it. A blank card title is answered `400` and says a title is "text of 1 to 80 characters that is not blank".

**Decisions.**
- `len_between` keeps its meaning. A rule named for length measures length.
- The joined pair is one rule that knows both, and a field still holds one rule. The proposal's general `and` between any two rules would have changed how every tier holds a rule; this ships the pair people need, and refuses every other pair by name.
- No `else` message on `not_blank`. It was a calc named `not_blank` in the book until today, with `else "Write a subject"`; the built-in says what it refused in its own words, and a calc is where an author's message goes.

**Narrowed for now**, each refused by name and filed with item 131: joining any two rules; `not_blank` in a native build.

**Found while doing this.** The native code that checks a rule ended in "anything else: do nothing". A new kind of rule would have been left out of a native build without a word. The native check now refuses `not_blank` by name before code is made, on a field and on a parameter, and a test holds it.

**Using all three tiers.** One declaration: the browser will not send a blank field, the server refuses one from any caller, and an assistant's tool schema says the text must hold a character that is not white space.

**Tested.** A new driver test file: blank text refused where a length alone let it through (spaces, a tab, a line end), alone, in either order, on a parameter at run time and as a constant at compile time; said only of text; no other pair joined; the native refusal's exact words. The rule's words in `corvid-ast`. The board's card test, with a blank title answered 400. The grammar test with the new production, the book test, the checker's 596 tests, the contract and JSON-plan tests, the examples, and the three recording checks.

**Not tested.** The browser's own refusal of a blank field was not driven in a browser; the attribute is written and the server's check is tested. A blank value in a model's answer was not driven through a live model.
