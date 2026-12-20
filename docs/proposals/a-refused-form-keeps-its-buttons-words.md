# A refused form keeps its button's words

Readiness item 228, from a tester of 0.2.6: "A refused form's button is named for the action ('Place hold') where the developer wrote 'Hold this book'."

This is slice 4 of [one shape for a refused input](one-shape-for-a-refused-input.md), written out on its own because it could be built before the slices ahead of it. Slices 1 and 2 below are on `main` (#1053 for `corvid serve`, #1057 for a built server and the hidden field).

## What happens today

A page draws a form with `form_for(place_hold, "Hold this book")`. A person leaves a field wrong and sends it. The server answers with the form again, holding what was typed, each refused field marked ([a refused form comes back](a-refused-form-comes-back.md)). The button on that second page does not say "Hold this book":

- for an action's form it says the action's name as words: "Place hold";
- for a route's form it says "Send".

The refusal is built from the request, and the request does not say which form sent it or what its button said. So the server writes words of its own. The person sees the page change its wording at the moment they are being asked to fix something.

## The design

Each `form_for` call in the source is a form the compiler can see. The compiler numbers them and keeps a table: for each form, its target and the label it was given, when that label is written as text in the source.

```corvid
ui.raw(form_for(place_hold, "Hold this book"))        # form 1: place_hold, "Hold this book"
ui.raw(form_for("POST /books", blank, "Add book"))    # form 2: POST /books, "Add book"
```

The form it draws carries its number in a hidden field, `corvid_form`, beside `corvid_csrf`. When the server refuses the form's values, it reads the number, finds the form in its own table, checks that the form's target is the one that was posted to, and draws the button with that form's label.

Nothing the caller sends is ever written on the page as the button's words. The number only chooses among labels the source declared for that target. A number that is missing, unknown or belongs to another target is ignored, and the button says what it says today.

`corvid_form` is reserved as `corvid_csrf` is: no action input or record field of a form may use the name, and the decoder leaves it out of the input as it leaves the token out.

### A label that is computed

`form_for(place_hold, t("hold"))` gives a label the compiler cannot read. Such a form is in the table without a label, and its refused page says what it says today. The reference says so, and the widening is on the list: the form carries its label signed with the server's own secret, so the server can show it again knowing it wrote it. That is a second mechanism with a key to manage, and the literal label covers every form in the book, the starters and the testers' programs, so it is not built first.

### How native code gets the same answer

Agreed with the session that owns native code, before anything is built:

- A form's number is a constant fixed when the program is compiled, on the `form_for` call in the lowered program, from one function. It is never a counter that runs as a page draws. The interpreter and native code both draw `form_for`, and both read the number from that one place.
- A built server is handed the table as one of the facts it is given about its program, beside the others the route table carries, and passes it to the function that draws the refused page.
- Every decoder of a posted form leaves `corvid_form` out of the input as it leaves `corvid_csrf` out, in `corvid serve` and in a built server alike. Otherwise one server would refuse a field the other ignores.

## All three tiers

- **Interface.** The person fixing a form sees the same button they pressed. Nothing for the developer to write.
- **Backend.** The table is one fact in the compiled program, read by `corvid serve` and by a built server through the same function that draws the refused page (`corvid_runtime::refused_form`), so the two cannot differ.
- **AI.** The table is what a person sees for each action: "the button 'Hold this book' on the book page runs `place_hold`". The agent graph already lists where a page offers an action; it can gain the label, so an assistant asked to "hold this book" can be matched to the action by the words on the page, from declared state and not from a screenshot. That is a later slice; the table makes it possible.

## Alternatives

- **Send the label in a hidden field and show it again.** Smallest to build. The server would then write caller-chosen words on a button of the application's own page. Escaping prevents markup, but not a page that says "Confirm" on a form posted from another site to an action anyone may call. Refused.
- **Use the label when every form for the action has the same one.** Needs no field. It silently says the wrong words on the second page as soon as two pages label the same action differently, which is exactly when the words matter.
- **Keep the server's own words and document them.** Leaves the finding as it is.
- **Sign the label.** Right for computed labels, and scheduled for them; more than literal labels need.

## Stability

A form gains a hidden field. A program whose record has a field named `corvid_form` stops compiling, with an error that says the name is reserved and offers another; this is listed under "What stopped compiling" in the release notes. No answer over JSON changes.

## Slices

1. The table in the compiled program, the reserved name, the hidden field in `form_for`, and `corvid serve` reading it for an action's form and a route's form. A test posts a wrong value from a form labelled in the source and reads that label on the page that comes back; another posts a number that belongs to a different target and reads today's words.
   **Built 2026-12-19, without the hidden field in `form_for`.** The table is `IrFile::forms`, numbered by `corvid_ir::form_numbers` and read from a call by `corvid_ir::form_number`; the reserved names are `corvid_types::action_input::FORM_OWN_FIELDS`; `corvid serve` finds the form with `corvid_runtime::refused_form::posted_form` and draws the form again with its number in it, so a second refusal keeps the words. `form_for` does not write the field yet. The interpreter and native code draw a form through one function and `crates/corvid-driver/tests/native_forms.rs` holds the two texts equal byte for byte, so the interpreter cannot write the field before native code passes the number too, and that is native code's area. Until then no browser sends the number and a person still sees today's words. The tests post the number themselves.
2. `form_for` writes the field on both engines in one change (the interpreter reads the number from the call; native code passes it to the same drawing), and the built server reads the same table (native code's area). One test, both servers.
   **Built 2026-12-19.** `browser_forms::route_form`, `action_form` and `blank_form` take the form's number and write the field after the CSRF field, only on a form that posts: a `GET` form sends its fields in the address, and a refused query is answered in JSON, so it carries none. The interpreter reads the number from the call's third argument; native code passes it to `corvid_form_route`, `corvid_form_action` and `corvid_form_blank` (0 for none). The built server's route table carries `IrFile::forms`, its refused-form page calls `refused_form_page_among` and `refused_route_form_page_among`, and its action-form reader leaves out the form's own fields with `leave_out_form_own_fields`, as `corvid serve` does. The two wrappers that passed no forms are removed. `crates/corvid-cli/tests/a_refused_form_keeps_its_button_on_both_servers.rs` starts both servers on one program and holds the drawn page, and the page for each refused post, equal between them.
3. The reference and the forms chapter say what the button says, and when it falls back.
4. Later: the agent graph lists a form's label with its action; a computed label, signed.

## Out of scope

`button_for` has no fields to refuse, so it has no refused page. The heading of the refused page, which names the action or the record, is unchanged.
