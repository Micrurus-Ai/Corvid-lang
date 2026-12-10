### A form with nothing filled in: `form_for(target, label)` (market readiness 15)

**Why.** `form_for` took the values a form opens with, so a form that creates something opened on values the author invented. A record with a refined field (`title: String where len_between(1, 80)`) has no valid empty value, so its form opened holding "Your title"; numbers opened at `0` and a choice on whichever variant was written. Pressing the button at once submitted values nobody chose.

**What changed.** `form_for(target, submit_label)`, with the values left out, renders the same form blank. The [proposal](../docs/proposals/blank-forms.md) has the design and the alternatives.

- **Checker.** `form_for` takes two or three arguments. With two, the target is resolved to its input record as before, and the record's id is kept for this call in `Checked.blank_forms`.
- **Lowering.** The two-argument call lowers to `BlankRouteForm` or `BlankActionForm`, carrying that id. The target is resolved once, by the checker.
- **Interpreter.** One function, `control`, draws a field's control from a value or, blank, from the field's declared type. Both forms use it, and the form with values renders exactly as before.
- **Blank controls.** Text is empty. A number, a `Bool` and a choice of variants are `required`, and a choice opens on an empty option that cannot be chosen.

**Design.** The values are either given or not: one builtin, one argument fewer, and the common case (a form that creates) is the shorter call. Considered and not chosen: a second name (`blank_form_for`); placeholders, which need a record value again; a draft record of `Option` fields, which doubles each form's types; a default per type, which is the same invention moved into the compiler.

**Narrowed, and filed.**

- A blank form whose record, or a field's type, is imported from another module is refused at compile time by name (15b).
- Refinements are not mirrored as browser constraints on either form (15a). The server's check is the one that counts.
- `form_for` runs on the interpreter; the native tier refuses it by name, blank or not, as before.

**Three tiers.** Backend: the action or route declares its input once. Frontend: a correct empty form from that declaration, with which controls must be filled in. AI: unchanged; an assistant calls the same action with the same checks.

**Tested.** The blank form for an action, a `GET` route and a `POST` route is compared whole, for a record with a refined field, a number, a float, a `Bool`, a variant type and plain text. The form with values is compared control by control. The checker's refusals for a blank form match those for the form with values, and the arity message gives both forms. `corvid callers` counts a blank form as a use. The existing form, browser-view and callers tests pass. Not tested: the imported-record refusal, and posting a blank form to a running server.
