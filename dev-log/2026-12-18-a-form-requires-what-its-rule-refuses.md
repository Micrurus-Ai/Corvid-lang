# A form requires what its rule refuses

**What was weak.** Readiness 182, second half. A text field refined by a calc of the program's own, `sku: String where valid_sku`, was drawn with no `required`. A person could send it empty; the server refused it one round trip later. A range rule (`not_blank`, `len_between(1, …)`) already drew `required`.

**What changed.** Once a program is lowered, the compiler runs each calc rule on a text field against `""`, the way it already runs constant calls to calcs (`mark_rules_that_refuse_empty_text` in `crates/corvid-driver/src/pipeline/constant_calls.rs`). A rule that answers `false`, or fails the way a constant that can never succeed fails, is marked on the field (`CalcRule::refuses_empty_text`). `Refinement::refuses_empty_text` is the one answer to "does this rule refuse `""`" for every form of rule, and `browser_forms::control` draws `required` from it. The list of failures that happen every time is now one function, `fails_every_time`, which the constant check and this step share.

**Why this form.** Slice 1 of `docs/proposals/a-forms-labels-and-required-fields.md` (#824). A browser's `required` refuses exactly `""`, so `required` is exact only when the rule refuses `""`. `required` on every text field that is not an `Option` (the finding's first wording), or on every field with a calc rule, would hold back empty text the server accepts. The proposal said the form would run the calc as it draws; it runs while compiling instead, because a built program's drawing has no interpreter, and the mark travels with the lowered types both tiers draw from. The proposal now says so. A rule that does not finish within the budget is left unmarked, and the server decides.

**Three tiers.** The form now matches the backend's rule. The assistant's schema does not carry it yet: the contract reads the source before lowering, and naming a calc rule in the contract is slice 3 of calc refinements.

**Both tiers.** A built program refuses any calc rule by name today (slice 4 of calc refinements), so this runs on the interpreter. When native code takes calc rules, it draws forms from the same lowered types through `browser_forms`, so the flag reaches it with no change.

**Tested.**
- New test `a_form_requires_a_field_whose_rule_refuses_empty_text` (`crates/corvid-driver/tests/calc_refinements.rs`). It fails with the compile-time step switched off and passes with it: a field ruled by `valid_sku` is `required`, a field ruled by a calc that accepts empty text is not.
- The other calc refinement tests, the form tests, and the workspace check, listed in the PR.

**Not tested.** A browser refusing to send the empty field; `required` is standard HTML and the drawing is held by the test.

**Still open in 182.** A label written beside the field. It changes grammar the interface side parses too, so it needs a proposal and a day's wait.
