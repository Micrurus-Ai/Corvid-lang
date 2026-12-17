### Forms are drawn in the runtime

**Why.** `form_for`, `button_for` and `address_for` run on the interpreter only, so a built server cannot serve the forms through which a person uses an application's actions. The [proposal](../docs/proposals/forms-in-native-code.md) moves the drawing to the runtime that both the interpreter and a built program link, so there is one drawing and no copy to drift. This is its first slice.

**What changed.** `crates/corvid-runtime/src/browser_forms.rs` holds the drawing: route and action forms, blank forms, buttons, addresses, the fields a page script reads, and a refused form drawn again. It reads a value's public JSON and the program's declared types. `crates/corvid-vm/src/interp/form.rs` is now a thin caller that converts with `value_to_json` and turns a refusal into an error at the call. `corvid serve`'s refused form calls the runtime directly. `corvid_vm::refused_action_form` and `corvid_vm::FormField` stay, re-exported.

**Decisions.**
- What kind of control a field is comes from the field's declared type, not the value it holds. Native code has the type and the JSON, not an interpreter value. A field of a type no control holds is still refused, with the same sentence.
- A value's text is `json_request_text` of its public JSON, the reverse of `request_text_json`, which both servers read form fields with. No new mapping from a value to text was written. One answer changes: a whole `Float` reads `2.0` where it read `2`. It is visible in the box, so it has a learnings entry; both read back as the same number.
- `address_for`'s caller splits its values into path parts, counted from the target, and the query record. The drawing refuses extra path parts rather than ignoring them.

**Tested.** The interpreter's library tests (323), the driver's form tests (`action_forms`, `blank_forms`, `text_that_is_not_blank`, `an_address_the_compiler_checks`), and the server tests that draw forms (`serve_actions` with the refused form, `browser_views`, `serve_calc_rules`, `a_form_takes_money_and_a_time`, `a_form_to_a_signed_in_route_carries_its_token`, `the_books_saved_form_is_not_sent_twice`). A new test, `a_whole_float_in_a_form_keeps_its_point`, fails before the move and passes after.

**Not tested here.** A built program drawing a form: that is the next slice, which adds the native entry points and one test that runs each builtin on both tiers. Until then `corvid build` still refuses `form_for` by name.

**Found.** `crates/corvid-cli/src/act_cmd.rs` matches `TextInputRefusal::RefusedFields` twice (a merge left a copy), so the compiler warns that the second arm is unreachable. It is in another session's area and was reported to it.
