### A generated form has labels a person can read and carries the field's rule

**Why.** Market readiness item 96, from the first AI tester, and part of launch spotlight 7 (the first run): `form_for` labelled a control with the raw field name and marked no text field as required, even when its rule refused an empty value.

**What changed.** In the one place a field becomes a control:
- the label is the field's name read as words, `due_date` as "Due date";
- `where len_between(min, max)` with `min` of 1 or more makes the text control `required` with `minlength`;
- `where between(min, max)` gives a number control its `min` and `max`.

**Decisions.**
- *Only checks the browser makes exactly as the server does.* There is no `maxlength`: a browser counts UTF-16 units where Corvid counts characters, so it would refuse text the server accepts. The server checks the greatest length, as it checks everything again.
- *A rule that is a `calc` reaches no attribute.* The browser cannot run it; the server does.
- *A declared label is a second slice.* When the field's name is not what the form should say, the author needs a way to say it. That is new syntax and gets its own proposal; item 96 stays open for it.

**Three tiers.** Backend: the rule is declared once, on the field. Frontend: the form's control carries it with nothing written. Assistant: unchanged by this slice.

**Tested.** A new test holds the label, the `required` and `minlength` of a text rule, the `min` and `max` of a number rule, that text with no rule is not marked required, and that there is no `maxlength`. The existing blank-form and filled-form tests hold the new markup. The gallery, board, README-example and serve tests (30) and the interpreter's unit tests (333) pass.

**Not tested.** No browser was opened, so how each browser words its own refusal is unseen.
