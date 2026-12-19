### Each form has a number, and `corvid serve` finds a refused form's button by it

**Why.** Market readiness item 228: a form drawn by `form_for(place_hold, "Hold this book")` and refused comes back with a button that says "Place hold", and a route's form with one that says "Send". The refusal is built from the request, which does not say which form sent it. This is slice 1 of [a refused form keeps its button's words](../docs/proposals/a-refused-form-keeps-its-buttons-words.md), without one part of it, named below.

**What changed.**
- **The compiler numbers every `form_for` call.** The number is the call's last argument in the lowered program, and `IrFile::forms` lists each form: its number, what it posts to (`/actions/place_hold`, or `POST /books`) and its label when the source writes the label as text. `corvid_ir::form_numbers::FormNumbers::number` is the one place a number is given, and `corvid_ir::form_number` the one place it is read from a call. A program of several files numbers its forms in one run.
- **`corvid_form` is reserved as `corvid_csrf` is.** `corvid_types::action_input::FORM_OWN_FIELDS` lists both names with what each carries. The two compile errors read their words from it, and `leave_out_form_own_fields` takes both out of a posted form before the action's input is read. A record field or an action input named `corvid_form` is the error the CSRF name gets, with "its own number" where that one says "its CSRF token".
- **`corvid serve` draws a refused form's button from the program's own forms.** `corvid_runtime::refused_form::posted_form` reads the number a post carries in `corvid_form`, finds the form, and takes it only when that form posts to the address the request came to. The button then says that form's label, and the form drawn again carries its number, so it keeps its words when it is refused a second time. A number that is missing, is not digits, names no form, is given twice or names a form for another address leaves the button as it was. So does a form whose label is not written in the source.

**Not built: `form_for` does not write the field.** The interpreter and native code draw a form through one function, and `crates/corvid-driver/tests/native_forms.rs` holds the two texts equal byte for byte. Native code would have to pass the number to that function too, and native code is another session's area. Writing the field on the interpreter alone would have made that test fail, so it is left for the change that does both. Until then no browser sends the number, and a person sees the words they saw before. The tests post the number themselves. The reference, the forms chapter and what works today say so.

**Decisions.**
- **The number is an argument of the call, not a table keyed by where the call is.** A blank form's record and a button's field already travel that way, and both engines read arguments. A span is an offset into one file, so two files could hold the same one.
- **Numbered while lowering, not by a pass over the finished program.** There is no walk of the lowered program that can change it, and lowering already visits each call once, in source order. A program of several files continues the count from the files lowered before.
- **A `GET` form is numbered too.** Every `form_for` call is treated alike in the table. Whether a `GET` form sends its number, which would put it in the address, is for the change that writes the field.
- **The built server's functions keep their signatures.** `refused_form_page` and `refused_route_form_page` are now the same page with no forms known; `corvid serve` calls `refused_form_page_among` and `refused_route_form_page_among` with the program's forms. A built server calls the second pair once it is handed the table.
- **Only digits are a number.** `+1` parses as a number in Rust and is not what a form drawn here sends, so it is refused before parsing.

**Edits in native code's area, each the least that keeps it building and none changing what it does.**
- `crates/corvid-codegen-cl/src/ownership.rs`: the rebuilt `IrFile` carries `forms` through.
- `crates/corvid-driver/src/native_ability.rs`: a test's `IrFile` literal gains `forms: vec![]`.
- `crates/corvid-codegen-cl/src/lowering/expr/form.rs`: the two patterns that take a form call's arguments accept the number after them and do not read it. Without this a built program with a form would stop with "a malformed call".

**Found and strengthened.**
- An action whose input record is imported from another file was not checked for a reserved name at all: `corvid_csrf` as a field of an imported record compiled. Both names are now refused there, at the parameter that takes the record. Its own commit, with a test that failed first.
- The forms chapter still said a native build refuses `address_for` and `form_for`. It has drawn both since 2026-12-17. Corrected, in its own commit.

**Found and not fixed.**
- `corvid_runtime::browser_forms::refused_action_form` is exported through three crates and nothing calls it.
- A built server takes the CSRF field out of an action's form with the constant alone (`ffi_bridge/action_endpoint_exports.rs`), not through the shared list. A form that carries `corvid_form` is still read correctly there, because the reader takes only the declared fields; the line belongs to the session that owns that file.
- The next release notes must list a field named `corvid_form` under "What stopped compiling". There is no notes file for the next release yet.

**Tested.** Each new test was run before the change and failed, except where noted.
- `crates/corvid-ir/src/tests/form_numbers.rs`: two calls get different numbers, each listed with its target and label; the same program compiled twice gets the same numbers; a `button_for` gets none. (It could not fail first by running: it did not compile before the table existed.)
- `crates/corvid-driver/tests/action_forms.rs`: `corvid_form` is refused for an action's parameter, a field of its input record and a route's form record, and not for a record read as JSON; an imported input record is held to both names.
- `crates/corvid-cli/tests/serve_failure_pages.rs`: an action's form, a second form for the same action and a route's form each come back with their own words and their number; a number for another address, none, junk, one given twice and a computed label get the words of before, and nothing sent appears on the page; a post that carries the number is read as one without it. (The last two passed before the change as well: they hold what must not change.)
- `corvid_runtime::refused_form::tests`: which posted numbers name a form.
- `cargo check --workspace --all-targets`; the library tests of `corvid-types`, `corvid-ir`, `corvid-runtime`, `corvid-vm`, `corvid-driver` and `corvid-codegen-cl`; `corvid-c-header`'s tests; the driver's `action_forms`, `blank_forms`, `book_snippets_compile`, `calc_refinements`, `callers`, `change_impact`, `an_unknown_type_is_one_error`, `text_that_is_not_blank` and `native_forms`, the last of which runs each form on the interpreter and as a built binary; the unit tests of `corvid-cli`; its `serve_failure_pages`, `serve_refusals_in_words`, `serve_actions`, `serve_calc_rules`, `serve_smoke`, `messages_name_no_internal_tasks`, `a_form_to_a_signed_in_route_carries_its_token`, `declared_field_labels` and `a_form_takes_money_and_a_time`; and `scripts/launch_check.py --on-a-pull-request`. The error reference was regenerated by its own test. No existing test's expected text changed, because no form's text did.

**Not tested.** The built-server tests (`native_routes`, `built_server_*`, `the_starter_board_serves_from_both_servers`) were not run: nothing a built server is given or answers changes while no form sends a number. Nothing was checked in a browser.
