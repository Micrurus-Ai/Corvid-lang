# A refused form keeps its button on both servers

The second slice of [a refused form keeps its button's words](../docs/proposals/a-refused-form-keeps-its-buttons-words.md). The first slice gave each `form_for` call a number and taught `corvid serve` to read one, but no form sent it.

## What changed

- `browser_forms::route_form`, `action_form` and `blank_form` take the form's number. Each writes `<input type="hidden" name="corvid_form" value="N">` after the CSRF field, on a form that posts only. A `GET` form sends its fields in the address, and a refused query is answered in JSON, not a page, so the number would buy nothing there and would show in the URL.
- Both engines pass the number to that one function:
  - the interpreter (`vm/interp/expr.rs`, `form.rs`) reads it from the call's third argument;
  - native code (`lowering/expr/form.rs`) passes it to `corvid_form_route`, `corvid_form_action` and `corvid_form_blank` as a sixth argument, 0 for none.
- The built server:
  - its route table carries the program's forms (`RunnerFacts::forms`, read back as `IrForm`);
  - its refused-form page calls `refused_form_page_among` and `refused_route_form_page_among`, as `corvid serve` does;
  - its action-form reader leaves out the form's own fields with `leave_out_form_own_fields`, where it removed only the CSRF field. A parameter form that sent `corvid_form` would otherwise have read it as input.
- The two wrappers that passed no forms (`refused_form_page`, `refused_route_form_page`) had no caller left and are removed.

## Tested

- New `crates/corvid-cli/tests/a_refused_form_keeps_its_button_on_both_servers.rs` starts `corvid serve` and a built server on one program. It checks:
  - the page of forms is the same from both, each posting form carries its number once, and the `GET` form carries none;
  - for six posts (three forms by their number, a number for a form that posts elsewhere, a label worked out at run time, no number), the button reads as expected and the two servers give the same page;
  - a numbered form that is not refused is accepted by both.
  With the built server's page calls given no forms, the test fails on the first post ("the two servers answer alike"); with them, it passes.
- `corvid-driver` `blank_forms` holds a blank form's whole text, so its two expected forms now carry the number field.
- Also run, and passed: `corvid-runtime` library tests, `corvid-vm`, `corvid-driver` `native_forms` (the two engines' drawn forms byte for byte) and `action_forms`, and `corvid-cli` `serve_failure_pages`, `serve_actions`, `native_routes`, `the_starter_board_serves_from_both_servers`, `declared_field_labels`, `native_route_calc_rules`, `a_form_to_a_signed_in_route_carries_its_token`, `serve_approver_page`, `the_books_saved_form_is_not_sent_twice`, `reading_club` and `build_server`. `cargo check --workspace --all-targets` is clean.
- `serve_smoke` passed except its two tests that load `tools.py` through Python. Those two fail the same way on `main` without this change on this machine, so the cause is the local Python setup, not this change.

## Not tested

- A browser. The page script fills `corvid_csrf` and leaves `corvid_form` as drawn; no session here drives a browser, so that is read from the script, not run.
