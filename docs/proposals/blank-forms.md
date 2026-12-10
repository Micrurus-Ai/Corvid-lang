# Blank forms

Market readiness, item 15. Status: decided, to build.

## The problem

`form_for` takes the values the form opens with:

```corvid
add = View(form_for(add_card, NewCard("", Todo, 0), "Add card"))
```

A form that creates something has no values yet, so the author invents some. Where a field is refined (`title: String where len_between(1, 80)`), an empty value cannot even be built, so the form opens holding "Your title" for the person to delete. Numbers open at `0`, and a choice opens on whichever variant the author wrote. A person who presses the button at once submits the invented values.

## The design

Leave the values out:

```corvid
add = View(form_for(add_card, "Add card"))
search = View(form_for("GET /search", "Search"))
```

`form_for(target, submit_label)` renders the same form with nothing filled in. The form with values, `form_for(target, initial, submit_label)`, stays as it is, for editing something that exists.

What a blank control is, by the field's type:

| Field type | Control | Empty state |
|---|---|---|
| `String` | text input | empty |
| `Int`, `Float` | number input, `required` | empty |
| `Bool` | choice of `true`, `false`, `required` | no choice made |
| a type of plain variants | choice of its variants, `required` | no choice made |

A number, a `Bool` and a variant have no empty value, so their controls are `required` and the browser asks for one before it sends the form. A choice opens on an empty, disabled first option, so no variant is picked on the person's behalf.

Text is sent as written, empty or not. The server checks every value against the field's type and its `where` refinement, as it does for any input, and a refused value answers the person with a page saying which field and why (the failure page, items 18 and B10-2b-5). Nothing is trusted because the browser allowed it.

The form is built from the target's input record alone, which the checker already knows: the action's one record input, or the route's `query` or `form` record. So a blank form needs no value of a type that has no valid empty value.

## Why this form

- **Shortest for the common case.** A form that creates is the first form most programs write. It is now the shorter call, with nothing to invent.
- **One way.** It is the same builtin with one argument fewer, not a second name. The values are either given or they are not.
- **Reads without the docs.** `form_for(add_card, "Add card")`: a form for `add_card`, with a button that says "Add card".

Considered and not chosen:

- **`blank_form_for(...)`.** A second name for the same thing with a part missing.
- **Placeholders** (`form_for(add_card, placeholders: NewCard("Your title", ...), ...)`). It needs a record value again, so a refined field's placeholder would itself have to satisfy the refinement, and a number or a choice has no placeholder. Hint text is a different need; see "Not in this slice".
- **`Option` fields in a draft record.** The author declares a second record with every field optional. It doubles each form's types and moves the check for "was it filled in" into user code.
- **A default per type** (`""`, `0`, the first variant). It is today's problem with the invention moved into the compiler: a person still submits values nobody chose.

## How it is built

- **Checker** (`checker/form.rs`): `form_for` takes two or three arguments. With two, the second is the label; the target is resolved to its input record as today, and `check_form_record` holds it to the field types a form can carry. The arity message names both forms.
- **Lowering** (`corvid-ir/src/lower.rs`): two arguments lower to new builtin kinds, `BlankRouteForm` and `BlankActionForm`, carrying the record's definition and the label. The record comes from the checker's resolution of the target, never from a second lookup.
- **Interpreter** (`interp/form.rs`): one function renders a field's control from its declared type and an optional value. The form with values and the blank form both use it, so the two cannot drift.
- **Tools.** `corvid callers`, the agent graph and change impact count a blank form as a use of its action or route, as they count a form with values.

## Three tiers

- **Backend.** The action or route declares its input once. Nothing is added for the blank form.
- **Frontend.** The page gets a correct empty form from that one declaration, including which controls must be filled in. No draft type and no invented values.
- **AI.** Unchanged, and that is the point: an assistant calls the same action with the same input type and the same checks. The blank form is only how a person starts.

## Not in this slice

- **Mirroring refinements in the browser** (`minlength`, `min`, `max`, `pattern`, and `required` on text whose refinement refuses empty). It would catch a mistake before the round trip, for blank and filled forms alike. The server's check is the one that counts, so this is a convenience; filed as 15a.
- **An imported record.** A blank form whose record, or a field's type, is imported from another module is refused at compile time, by name, saying to declare it in this module or pass values. A running form looks types up by this module's ids; filed as 15b.
- **Hint text and field labels chosen by the author.** A label is the field's name today, on both forms.
- **A built server.** `form_for` runs on the interpreter today; the native tier refuses it by name, and the blank form is refused the same way until forms are native.

## Tests

- A blank form for an action and for a `GET` and a `POST` route: each control is empty, numbers and choices are `required`, a choice opens on no variant, and the CSRF field and action attributes are as on the form with values.
- A record with a refined field, which has no valid empty value, gets a blank form.
- The form with values renders exactly as before, from the same function.
- The checker refuses a wrong label type, an unknown target and a record a form cannot carry, as on the form with values, and the arity message names both forms.
- `corvid callers` lists a blank form as a use.
