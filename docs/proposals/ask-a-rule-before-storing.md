# Ask a rule before storing

**Status:** built, for readiness item 697. Slices 1 to 4 are built: the checker, the interpreter, `corvid serve`, the pages, native code and the built server. What building slices 2 and 3 changed is under [Amendments](#amendments-made-while-building-slice-2) and [Amendments made while building slice 3](#amendments-made-while-building-slice-3).

## What is wrong

Three of five testers wrote an action like this one and got a bare `500`:

```corvid
table Person:
    key id: Int numbered
    name: String where len_between(2, 60)

action add_person(name: String where not_blank) -> Person:
    return Person.add(name.trim().to_upper())
```

A caller sends `" a "`. The input's rule passes it. The program tidies it to `"A"`, and the column's rule refuses `"A"`. Nothing is stored, which is right. The caller is answered `500 handler_failed`, "the server log has the details", on both servers. Only the log names the column.

A caller cannot tell its own input from an outage, and a person at the form is told nothing to change.

## Why the stop itself is right

A rule that a program's own value breaks stops the run. The types chapter says why: "it came from the program, so the line that built it is the bug". That holds here too. If the program had computed `points` wrongly, answering the caller `400` would blame them for a fault they cannot fix, and a dashboard that watches for `5xx` would miss a real bug. So a breach nobody handled stays a stop, and stays `500`.

What is missing is a way for the program to **handle** it. Today the author can only write the rule a second time:

```corvid
    if tidy.len() < 2:
        return Err("too short")
```

That is a second copy of `len_between(2, 60)`, and it drifts the day the column's rule changes.

## The design

A field that carries a rule can be asked whether it takes a value:

```corvid
action add_person(name: String where not_blank) -> Result<Person, Refused>:
    tidy = Person.name.check(name.trim().to_upper())?
    return Ok(Person.add(tidy))
```

- **`Type.field.check(value)`** is `Result<T, Refused>`, where `T` is the field's type. It is `Ok(value)` when the field's rule takes the value, and `Err(refused)` when it does not. It asks the one rule the field declares: a built-in rule, a `calc` rule, or several. It stores nothing and has no effect.
- **`Refused`** is a built-in record:

  | Field | Holds | For the program above |
  | --- | --- | --- |
  | `field` | the field's name | `name` |
  | `rule` | the rule as written | `len_between(2, 60)` |
  | `message` | the sentence a person reads | `Write text of 2 to 60 characters.` |
  | `found` | the value, as text | `"A"` |

  The sentence is the one a refused parameter already gets, from the same function. A secret is never put in `found`: asking a rule about a secret value is settled in slice 2, by refusing it at compile time if nothing better holds.
- **An action that returns `Err(Refused)` answers `400`**, through the one writer of refusals, with the entry a refused parameter gets: `path`, `rule`, `message`, `found`. So:
  - a JSON caller reads the same shape it already reads for its own input;
  - a posted form comes back with the sentence beside the field named `name`, or above the form when no field has that name;
  - an assistant's call is refused with an entry it can correct.

  An action may return `List<Refused>` as its error to refuse several fields at once.
- **A breach nobody checked is still a stop and a `500`.** The server's log line gains the line to write: "to answer the caller instead, ask the rule first: `Person.name.check(...)`".

Nothing existing changes meaning: `Person.add(...)`, a record written out, a record update and a field assignment stop on a broken rule exactly as before.

### Why this form

- **It names the rule by where it is declared.** `Person.name` is the one place the rule lives. A reader who has never seen `check` reads "check this value against Person's name".
- **It is not tied to tables.** A record's field, a table's column and an action's input record all carry rules the same way, and all can be asked the same way.
- **It needs no new keyword and no new grammar.** `Person.name.check(x)` already parses as a method call; the checker gives it its meaning. If building it shows the parser needs a change, `docs/reference/grammar.md` changes in the same pull request.

### Alternatives considered

- **Answer `400` for any unhandled breach inside an action.** This is what the item first asked for. Rejected: a program's own bug would be reported as the caller's mistake, monitoring for `5xx` would miss it, and the value shown in `found` could be one the program computed from data the caller may not see. Which values a caller may be shown is a privacy choice, and it must not be made by default.
- **Make `add` and `save` return a `Result` whenever the table has a rule.** This follows what `unique` does. Rejected: every table with a rule would break every existing `add`, against the stability promise, and the breach happens where the row is built, not where it is written, so `save` would be the wrong place.
- **Let `try ... else` catch a broken rule.** Rejected: `try` is for outages. A program with a `try` round a faulty line would start hiding its own bug behind the fallback.
- **A keyword, `checked Person{...}`.** Rejected: a new keyword, a nested `Result` on a table with a `unique` rule, and it asks every field at once, so the program cannot say which input the refusal belongs to.

## Using all three tiers

- **Backend.** The rule is declared once on the column. The program asks it there and does not copy it.
- **Interface.** A returned `Refused` redraws the posted form with the sentence beside the field, as a refused input does, with nothing written for it.
- **AI.** An assistant that calls the action gets a refusal entry with the rule and the sentence, in the shape it already reads, so it can correct the call. Nothing new is shown to it: the program chose to return the refusal.

## On both engines

`check` is the predicate both engines already call to hold a rule (`refinement_breach` on the interpreter, `hold_refinement` in native code). Today a breach takes the branch that stops. `check` takes a branch that builds `Err(Refused)` from the same rule, with the sentence from the one function that words rules. A `calc` rule is run the same way and its refusal carried over. The status and the body come from the one writer in `corvid-public-json`, which both servers call.

One test runs one program on the interpreter and as a built server and compares: an accepted value, a refused value's `400` body whole, the form drawn again, and an unchecked breach's `500`.

## Slices

1. This proposal (Desktop, 2026-12-28).
2. The checker, the interpreter and `corvid serve` (Desktop, 2026-12-28): `Type.field.check`, `Refused`, the `400` for a returned `Refused`, the log line. Native code refuses `check` by name until slice 3.
3. Native code and the built server (Mac, 2026-12-28), with the both-engines test. Item 697 is ticked when this is on `main`.
4. The pages (Desktop, with slice 2): the tables chapter, the first-application chapter, the field-rules reference, and the published schema, which gains the `400` for an action whose error is `Refused`.

## Stability

Nothing that works today changes. `Refused` becomes a built-in name; a program that already declares a type called `Refused` keeps its own, and the compiler says so where it uses `check`. This is checked in slice 2 with a test.

## Amendments made while building slice 2

- **A `Secret` is not asked.** `Type.field.check(value)` on a field whose type holds a `Secret` is a compile error (`E0410`): a refusal shows the value it refused, and a secret is never shown. Nothing better held: a refusal with `found` left empty would be a second shape of `Refused` for every reader to handle.
- **Untrusted text never reaches a refusal.** `found` is a `String`. A field cannot be declared to hold `Tainted` text, and `Tainted<String>` is not a value of a `String` field, so `check` is never handed it: the checker refuses the call as a type mismatch. This is held by a test.
- **A route that answers `json` is answered as an action is.** The status of a returned error is one rule for both (`corvid_abi::action_status`), so a route declared `-> json Result<T, Refused>` answers a returned refusal `400` with the same body. Its entries say `in` by how the route's input arrives: a posted form, else the body of a request that has one, else the query.
- **The contract lists no returned-error status for such an action.** A generated client reads a typed `Err` from the body at each status the contract lists. A returned refusal's body is a refused input's, so the contract lists none, and a client meets the `400` as it meets a refusal of its own input. OpenAPI describes the `400` and gives `200` as the `Ok` case alone.
- **The entry's `label` is made from the field's name.** `Refused` holds the field's name and not its `shown as`, so a refusal listed at the top of a page says "Name", where a refused input says the field's `shown as`. Beside a form's field the form's own label stands. Filed with slice 2.
- **The examples wrote `upper()`;** the method is `to_upper()`.

## Out of scope

- A compile-time warning when a computed value flows into a ruled column unchecked. The compiler could see it; it is filed with slice 2.
- Asking every rule of a record at once (`Person.check(...)`), filed with slice 2.

## Amendments made while building slice 3

- **Native code asks the rule through the runtime.** Compiled code passes the value, the plan of the record that declares the field and the field's name to one runtime call, which reads the rule from the plan and asks it by the one reading of a rule the interpreter uses (`corvid_public_json::rule_breach`), or runs the calc through the program's compiled entry under its budget. Compiled code builds the `Refused` record from the four texts the call writes. Holding the check inline, as `hold_refinement` does, would have been a second way of reading each rule and of showing a refused value. A record that holds a value native code cannot write as JSON yet cannot have a field asked in a native build; that build is refused by name, as before.
- **A built server says a returned refusal apart from a returned error.** Its runner writes its returned-error line with ` refused` after the status, so the server answers `400` and draws a posted form again holding what was typed, as `corvid serve` does, and not as an error the action returned.
- **A built server's log names the `check`.** Compiled code names the field before it stops on a breach of a rule `check` can ask (`corvid_ir::rule_can_be_asked`, the one rule both servers ask), and a run that is serving a request adds the same sentence `corvid serve` logs. A run from the command line stops with the interpreter's words alone.
- **A list built in a `match` arm is compiled.** The test program's `Err(scored) -> [named, scored]` was refused by native code, which did not compile a list literal in an arm. A list takes each item as a record built with named fields takes its values, so it is compiled now, held by a parity test under the leak detector. A map built in an arm is still refused by name.
