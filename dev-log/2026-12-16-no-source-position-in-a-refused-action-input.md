### No source position in a refused action input

**Why.** A value an action's own rule refuses was answered with a detail beginning `[0..0]`, the error's place in the source, in the JSON, on the browser's page and in `corvid act` (readiness item 167, seen by two testers). A route's refusal lost it on 2026-12-14; an action's kept it, because the same body was built in a second and a third place.

**What changed.** One function, `action_calls::rule_refusal`, builds the body for a value a rule refuses. A route's body, form and query and an action's JSON input are all answered from it, so they cannot drift again. An action's form reads the same words without the position. Nothing else in the answer changes: the `error`, `field`, `rule` and `message` are as before.

**Tested.** `serve_calc_rules` (4 tests): an action's JSON refusal begins with the field; an action's form refusal and `corvid act` carry no `[0..0]`. Both new assertions failed before the fix. On Linux.

**Not tested.** The browser's refusal page was not opened in a browser; it shows the same detail the form's answer carries. The rest of the command's tests were not run here; CI runs them.

**Found and left open.** A refused form still answers `invalid_form` with a detail and no field, where JSON answers `invalid_input` with `field`, `rule` and `message`: that is item 166, which needs a proposal because both shapes are published.

**Both tiers.** This is a message of `corvid serve` and `corvid act`. Native code refuses, by name, to build a program whose field carries a rule of its own (it does not run such rules yet), so a built server has no such refusal to word.
