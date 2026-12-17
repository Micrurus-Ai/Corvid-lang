# Forms in a built program

Status: proposed 2026-12-17 by the Mac session. Builds the open item "A form is not built into a native program" on the [backend and AI roadmap](../backend-ai-roadmap.md).

## The problem

`form_for`, `button_for` and `address_for` run on the interpreter only. `corvid build` refuses a program that uses them and names `form_for`. So a built server serves `std:ui` pages but not the forms that let a person use the application's actions from a page. Desktop's #800 also had to take one case, "an action's form it refuses", out of the test that holds a built server to `corvid serve`. A built server cannot draw that form again with the person's values and the reasons each was refused.

A program shows the problem in a few lines:

```
type Card:
    title: String where len_between(1, 80) and not_blank
    points: Int where between(0, 10)

action add_card(card: Card) -> Card requires authenticated:
    return card

page "/" -> html:
    return ui.page("Board", form_for(add_card, "Add"))
```

`corvid serve` answers `/` with a form whose controls carry `required`, `minlength`, `min` and `max`, a CSRF field, and the label "Add". `corvid build` refuses the program.

## The design

**One drawing, both tiers.** The drawing lives in `crates/corvid-vm/src/interp/form.rs` today and reads the interpreter's own `Value`. It moves to a module of `corvid-runtime`, `browser_forms`, which reads a value's **public JSON** and the program's declared types.
- The interpreter already depends on `corvid-runtime`, and a built program links it.
- The interpreter converts with `value_to_json`, as it does for every answer.
- Native code already encodes any value it holds as public JSON (`lower_json_encode`).

So there is one drawing and no second copy that could drift. Desktop's `browser_answers::refused_form_page` is already in `corvid-runtime`; the controls it wraps, from `corvid_vm::refused_action_form`, move with the rest.

**What a control holds.** A control holds one of three things (Desktop's `Held`, from #800):
- **A value the program gave.** Its text is read from the value's public JSON by `corvid_public_json::request_text::json_request_text`, the exact reverse of `request_text_json`, which both servers already read form fields with. No new mapping from a value to text is written.
- **The text a person sent.** It is kept exactly as typed and never goes through JSON. A refused `four` in a number field has no JSON value, and the form drawn again shows `four`.
- **Nothing,** for a blank form.

A control may also carry a refusal. The marks #800 writes stay byte for byte: `id`, `aria-invalid`, `aria-describedby` and `autofocus` on the control, then the sentence in `<p id="corvid-refused-…" class="corvid-refused">` after `</label>`. A choice whose sent text names no option opens on nothing.

**The types come from the plan.** A native call passes the decode plan of the value's type, as every typed native entry point does. The plan carries the declared records with their fields and rules (`DecodePlan::types`), which the drawing needs: the label, the control for each type, `required`, `minlength`, `min`, `max`, and choices for a variant. A plan cannot carry a calc used as a rule, and refuses one by name. So a form over a field with a calc rule stays refused by `corvid build`, naming the field, as every plan does, until plans can run a calc.

**One native entry point per builtin,** each taking the target text, the label, the value's public JSON, and the plan:

| Builtin | Source | Entry point |
| --- | --- | --- |
| `RouteForm` | `form_for("POST /save", initial, "Save")` | `corvid_form_route` |
| `ActionForm` | `form_for(save, initial, "Save")` | `corvid_form_action` |
| `BlankRouteForm` / `BlankActionForm` | `form_for(save, "Save")` | `corvid_form_blank` (no value; the plan's root is the record) |
| `ActionButton` | `button_for(archive, card, "Archive")` | `corvid_form_button` |
| `RouteAddress` | `address_for("GET /notes/{id}", id, query)` | `corvid_route_address` |
| `BrowserFields` | the fields a page script reads | `corvid_browser_fields` |

Each returns a `String`. A refusal, such as an empty path part in `address_for`, stops the program with the interpreter's sentence, as any native runtime error does.

## The three tiers

- **Backend:** a form's controls carry the rules the server holds, from the same declaration. A built server and `corvid serve` draw the same controls and check the same values.
- **Interface:** a person gets the same form, with the same labels, keyboard access and checks in the browser, from a built server as from `corvid serve`. A refused form comes back with its values and reasons on both.
- **AI:** forms are how a person uses an action; an assistant uses the same declared action directly. Nothing here exposes anything new to an assistant.

## Alternatives considered

- **Draw forms in generated native code.** Every control written in Cranelift would be a second copy of the drawing, and would drift. Refused.
- **Keep the drawing in `corvid-vm` and link the interpreter into built programs.** A built program does not carry the interpreter (AGENTS.md, "Done means the interpreter and native code"). Refused.
- **A new crate, `corvid-forms`.** Cleaner in isolation. But the refused-form page is already in `corvid-runtime`, and the drawing needs nothing that the runtime does not already depend on. A module keeps the page and its controls together.

## Slices

1. **Move the drawing** (done 2026-12-17; one answer changed, a whole `Float` now reads `2.0`, see the dev-log), after #800 is on main, since #800 changes the drawing this moves. `corvid-runtime::browser_forms` draws from public JSON and types. The interpreter calls it. The HTML is byte-for-byte what it was, held by the existing form tests (`text_that_is_not_blank`, the blank-forms tests, `std:ui` and serve tests). This is a pure move plus the JSON-to-text change, with no change to any answer.
2. **Native calls** (done 2026-12-17). As built, native code encodes each value with the encoder `to_json` uses and passes its JSON text with the type's plan, so the runtime reads no native layout. `address_for` passes its values and their plans in three arrays with a count, and the runtime splits them into path parts and the query as the interpreter does. The fields a page script reads come back as the map itself, built by the runtime in the interpreter's order, since this build's JSON reader sorts an object's keys. The entry points above, their lowering, and lifting the `native_ability` refusal. A test runs each builtin on the interpreter and as a built binary and compares the HTML.
3. **A built server's forms** (done 2026-12-17). The page that brings a refused form back moved from `corvid serve` to `corvid_runtime::refused_form`, so both servers answer through it. The built server keeps a browser's form posted to an action, reading no further than its body limit, and hands it to the runner's browser answer. The route table carries each action's form as decode plans. Form-encoded text is read by one parser, `corvid_text::form_values`, where three servers' code each split it by hand. A both-servers case posts a form drawn by each server. "An action's form it refuses" moves back into the alike list of `native_routes`.

## Out of scope

The page script that sends a form, which both servers already serve alike; and new kinds of control.

## Stability

Slice 1 changes no answer. Slices 2 and 3 widen what `corvid build` accepts; no program that builds today changes.
