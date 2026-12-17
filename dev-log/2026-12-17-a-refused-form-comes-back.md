# A refused form comes back, holding what was typed

2026-12-17. Market readiness item 151, slice 2 of [the proposal](../docs/proposals/a-refused-form-comes-back.md), with 166 and 168.

## What was done

A person who posts a form to an action and has a value refused used to be shown a page that named the problem, with the form and everything they typed gone. Now `corvid serve` answers that `400` with the action's form again:

- each field holds the text that was sent, so nothing is typed twice;
- every refused field is marked (`aria-invalid`), tied to the sentence under it (`aria-describedby`), and the first is where focus starts (`autofocus`);
- a list at the top names each refused field by its label and links to it;
- the status stays `400`, a program sending JSON or the page script gets the refusal's JSON as before, and "Back" still goes to the page the form came from.

How it is built:

- The form is drawn by the one function that draws `form_for`'s controls (`crates/corvid-vm/src/interp/form.rs`, `control`). That function learned to hold text as sent, not only a typed value, and to mark a refused field. `corvid_vm::refused_action_form` draws the whole form from the action's fields. The output of `form_for` itself is unchanged; the driver's form tests hold it.
- The page around it, its heading ("Move card: two things to fix") and the sentence for each refused field are `corvid_runtime::browser_answers::{refused_form_page, refused_field_sentence}`, where a built server can call them when it draws forms.
- `crates/corvid-cli/src/serve_cmd/refused_form.rs` reads the refusal's JSON (every `refused` entry, or the one field a calc rule names) and the posted form, and answers the page.

## Decisions

- **The action's form, not the person's page.** Corvid cannot re-run a person's page with their half-filled form in it. The form comes back on a page of its own, as the proposal says.
- **The button says the action's name** ("Move card"). The label the author gave `form_for` is not known when a post arrives; the action's name as a person reads it is.
- **A choice whose sent text names no option opens on nothing**, so no option is picked on the person's behalf.

## Narrowed

A built server does not draw forms yet (`form_for` is refused at build), so it answers a refused form with slice 1's page, which says what to fix without the form. `crates/corvid-cli/tests/native_routes.rs::a_browser_is_answered_alike_by_both_servers` holds that one difference by name, and the widening is on the backend list with the item "A form is not built into a native program".

## Found

- **Merging the two pull requests this builds on conflicts** in `act_cmd.rs`, `action_calls.rs` and `serve_cmd/actions.rs`: the refusal pages (#779) added `RuleRefused` where every-refused-field added `RefusedFields`. Both are kept here. The variant `Refused` is no longer built by anything and was removed. Whichever of the two merges second will meet the same conflict.
- **A sentence under a field says "`four` is not an Int".** The words come from `corvid_public_json::request_text`, shared by both servers, and "Int", "Float" and "Bool" are type names, not words a person knows. That is a wording change of its own, which reaches the JSON `detail` too, so it is the next pull request rather than part of this one.
- My own mistake: the script I used to resolve the merge did not handle files with Windows line endings, and left conflict markers in a local commit. The build caught it before anything was pushed; the commit was corrected and the script now refuses to leave a marker.

## Tested

- `serve_actions::a_refused_form_comes_back_holding_what_was_typed` (new): the form again, the typed values, the marks, the focus, the list, the way back, and the JSON for a program. The whole `serve_actions`, `serve_calc_rules`, `a_form_takes_money_and_a_time` and `browser_views` files: 34 passed.
- `native_routes::a_browser_is_answered_alike_by_both_servers`, with the one difference: passed.
- The driver's `action_forms`, `blank_forms` and `text_that_is_not_blank` (20 passed) and the vm's form tests (16 passed): `form_for`'s output is unchanged.
- Unit tests for the page, the sentences and reading a refusal: passed.
- In Chromium, by hand (Playwright, not a test in the repository): a plain form posted with a refused value lands on the page with focus on the first refused field; its accessible name is "Card", its description the sentence under it, and it is marked invalid; Tab moves to the next control.
- Not tested: the new test was not run against the code before the change. It cannot pass there, because the old page draws no form. Not tested with a real screen reader: the accessibility tree was read instead.
