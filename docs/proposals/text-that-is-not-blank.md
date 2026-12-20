# Text that is not blank

**Status:** decided 2026-12-14. Built 2026-12-15, narrowed as the last section says. Market readiness item 131, from the second AI tester. The book now shows the way that works today.

## The problem

`title: String where len_between(1, 80)` reads as "a real title". It accepts three spaces, because a space is a character. The tester's first application stored a ticket whose name was blank.

A calc rule can refuse blank text today, and the book now says how. It falls short of what a table needs: a field takes one rule, so the calc replaces the length rule and with it the browser's own check and the bound in the action's schema; a calc rule cannot be on a table's column yet; and a native build refuses a program that has one.

## The design

Two small things, which together read as plain words:

```corvid-fragment
table Ticket:
    key id: Int numbered
    subject: String where len_between(1, 80) and not_blank
```

1. **A field's rules can be joined with `and`.** Each is checked, in order, and the first one refused is the one named. Today a field takes one.
2. **`not_blank` is a built-in rule,** like `between` and `len_between`: text with at least one character that is not white space. Being built in, every tier can check it with nothing run: the interpreter and native code, a form in the browser (`pattern`), the action's schema for an assistant (`pattern`), and a table's column (`CHECK`).

`len_between` keeps its meaning exactly. It is named for length and measures length.

## Alternatives considered

- **Make `len_between(1, …)` refuse blank text.** No new word, and it is what most authors mean. But a rule named for length would be doing something else, a value accepted today would be refused tomorrow, and a row of spaces already in someone's table would stop being readable.
- **Trim every form value before checking it.** It fixes the form and not the JSON body, the assistant's call or the row; and it changes what the author's program receives without the source saying so.
- **Leave it to a calc.** That is today, with the three limits above.
- **A separate text type** (`Text` that is never blank). A second kind of string for one rule.

## Using all three tiers

One declaration reaches the browser's check, the server's, the assistant's schema and the table's constraint. That is the point of making it built in: a calc can be run only where Corvid code runs.

## Slices

1. `and` between rules: grammar, the checker, the interpreter, messages. Grammar shared with the frontend: this proposal is the notice.
2. `not_blank`: every tier listed above, and the migration planner's `CHECK`.
3. The starters and the book's examples use it where a blank value would be a fault.

## As built, 2026-12-15

`not_blank` is built, alone and joined to a length in either order (`len_between(1, 80) and not_blank`), on a record's field, a variant's field, a table's column and a parameter. It is held wherever a value is made: in code, from a form, from a JSON body, from a model's answer and an assistant's call. A blank constant in the source is refused before anything runs. A form's field carries the rule to the browser, the contract and the action's schema carry it as a `pattern`, and the starter board and two of the examples use it.

Narrowed for now, each refused by name and filed with market readiness item 131:

- **A length and `not_blank` are the one pair of rules that can be joined.** This proposal's first slice was `and` between any two rules. A field still holds one rule; the joined pair is one rule that knows both. `between(1, 9) and valid_code` is a parse error that says so, never read as its first rule alone.
- **A native build does not check `not_blank`.** It refuses a program that uses it, naming the field or parameter. *Widened 2026-12-17:* a built program checks it, asking the runtime the same white-space rule the interpreter asks (`Refinement::admits_text`).
- **A table's column is held by Corvid when a row is written**, as every rule on a column is, and not by a `CHECK` in the database. A row written to the database by something other than Corvid is not held.
- **`not_blank` takes no `else` message.** It says what it refused in its own words; a calc is where an author's message goes. *Superseded 2026-12-21: every built-in rule, `not_blank` included, takes `else "<message>"` (`dev-log/2026-12-21-a-built-in-rule-says-the-authors-words.md`).*

## Non-scope

- `or` between rules, and rules on a list's items.
- Changing what `len_between` means.
