# A form's labels, and which fields it requires

**Status:** proposed 2026-12-17. Market readiness item 182. Part 1 is new grammar, so it waits one working day for an objection before it is built. Part 2 changes no syntax and no meaning, and is built now.

## The problem

A tester built a form with `form_for` from a record with a field `value_eur`.

- **The label could not be set.** The form labels a field with its name as a person reads it, so `value_eur` is "Value eur", and nothing changes that.
- **A field the author's own rule refuses when empty is not `required`.** `sku: String where valid_sku` refuses an empty `sku` on the server, but the form lets the person send it empty and only then shows the refusal. A rule Corvid knows, such as `where not_blank` or `len_between(1, 80)`, already makes the field `required` in the browser.

## Part 1: a label written beside the field

```corvid-fragment
type Expense:
    value_eur: Decimal shown as "Value (€)"
    note: String shown as "What it was for"
    paid_on: Instant
```

`shown as "..."` after a field's type is the words a person sees for that field, wherever Corvid shows it:

- the label of the field in a form `form_for` draws;
- the field's name in the sentence of a refusal shown to a person ("Value (€) must be a number between 1 and 2000");
- the field's description in the schema an assistant is given for an action, so the assistant and the person read the same words.

A field without it keeps today's label, its name as a person reads it. The JSON a program sends and receives keeps the field's name: `shown as` changes only what a person reads, never a key.

### Why this form

- **It reads as what it does.** "`value_eur`, shown as Value (€)." A first-time reader needs no page for it.
- **One declaration, every tier.** The label is written once, on the type, and reaches the form, the refusal page and the assistant's schema from there.
- **It sits beside `renamed from`,** the other plain-words clause a field takes.

Considered and left:

- `@label("Value (€)")` before the field. An annotation hides a reader-facing fact in a form built for compiler settings, and Corvid's other field clauses are words after the type.
- A label argument to `form_for`, as in `form_for(add_expense, "Save", labels: ...)`. The same field in another form, a refusal or an assistant's schema would show the old name, so there would be two copies of one fact.
- A comment above the field. Comments are for programmers; a form should not read them.

## Part 2: `required` from the field's own rule

A field whose rule refuses an empty value is `required` in the form, whatever the rule is. For a rule Corvid knows, that is decided as today. For a rule of the author's own, a calc, the compiler asks the rule: once the program is lowered, it runs the calc on the empty text, as it runs any constant call to a calc, and marks the field when the calc refuses it (answers `false`, or fails the way a constant that can never succeed fails). The form draws a marked field `required`.

A calc is a pure function, so running it while compiling cannot do anything else, and gives the answer the server will give. The browser's check stays exactly the server's: a field is `required` in the browser only when the server would refuse it empty. A rule that does not finish within the compiler's budget is left unmarked, and the server decides.

*Built 2026-12-18.* This first said the form would run the calc as it draws the field. Running it while compiling was chosen instead: a built program's drawing has no interpreter to run a calc with, and the mark travels with the lowered types that both tiers draw from, so one answer serves both.

Considered and left: **`required` for every text field that is not an `Option`**, which the tester suggested. Today an empty `String` is a valid value, and a program may accept one. Refusing it in the browser would make the browser stricter than the server. Refusing it on both would change what a correct program does. Corvid already has a way to say a text must be filled in, `where not_blank`, and the testing chapter and the guide will point to it.

## The three tiers

- **Interface:** labels a person reads, and a form that says what must be filled in before it is sent.
- **Backend:** nothing new is checked; the rule that decides on the server is the one the form asks.
- **AI:** an assistant reads the same label as the person in the action's schema, and the same rule decides what it may send.

## Both servers

Part 2 is in the form's drawing, which a built server does not have yet (`docs/proposals/forms-in-native-code.md`). It moves with that drawing. Part 1's label is part of the type, so the contract, the refusal sentence and the assistant's schema carry it on both servers. The form's label moves with the drawing.

## Stability

Part 1 is an addition: new optional words after a field's type. Part 2 adds `required` to some form fields, and a person is told sooner what the server would have refused anyway. No program's results change.

## Slices

1. Part 2: `required` from a calc rule, with a test that a form for `sku: String where valid_sku` marks `sku` required and one for a calc that admits empty text does not.
2. Part 1: `shown as`, in the grammar, the checker, the form, the refusal sentence and the assistant's schema, after the working day.
