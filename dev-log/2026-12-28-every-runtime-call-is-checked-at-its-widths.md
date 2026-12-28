# Every runtime call a built program makes is checked against its export, at its widths

Readiness item 434, found while building 414.

## What was weak

The code generator declares about 330 runtime functions in one place (`declare_runtime_funcs`), and a test reads those declarations back and checks each one against the runtime's export of that name. Nine more were declared by hand inside `expr/refinement.rs`: the six handlers that stop (or, in a library, hold) a value outside its field rule, `corvid_decimal_outside`, `corvid_decimal_breaks_places`, and `corvid_rule_breached_at` from #1520. The check never saw them. It also compared only how many parameters a function takes and whether it answers, not their widths.

## What changed

- `lowering/runtime/refinement_funcs.rs` declares the nine with the rest of the runtime's calls (`RuntimeFuncs::refinements`), as `form_funcs.rs` does for forms. `refinement.rs` uses those ids and declares nothing itself.
- The export check reads each parameter's and the answer's width: from the Cranelift signature on one side, and from the Rust or C types on the other. A parameter must be declared at least as wide as the export reads it, and of the same kind (whole number or floating point). A narrower whole number in a full register is how the calling convention passes a `Bool`. An answer must be declared no wider than the export writes it. A type the check does not know the width of is named as a problem, never passed over. `CompiledArm`, a function pointer, was the one such type, and it is now listed.
- Of 332 declarations, none disagreed at its widths.

The overflow handler, also named in the item, was already declared where the check reads it. A tool's `__corvid_tool_json_<name>` entry and the C library's `atexit` are not the runtime's exports. The check's own comment says so.

## Tested

- `every_declared_runtime_function_matches_its_export` passes with 332 declarations. With `corvid_rule_breached_at` declared with two parameters on purpose, it failed and named it ("2 parameters declared, 1 exported"). The declaration was then put back.
- New `a_width_the_call_does_not_set_is_a_disagreement` holds the width rule itself: a `Bool` in a full register passes; a narrower parameter, a wider answer, a whole number for a float, a missing answer and an unknown type each fail.
- The native field-rule tests in corvid-driver all pass: `a_built_in_rule_says_the_authors_words`, `a_range_on_a_decimal`, `a_rule_is_asked_before_storing`, `a_rule_on_an_optional_field`, `alias_refinements`, `at_most_places_on_a_decimal`, `native_parameter_refinements`, `refinements_hold` (the library's hold handlers) and `calc_rules_native`. So do these in corvid-cli: `a_rule_is_asked_alike_on_both_engines`, `a_rule_is_asked_alike_on_both_servers`, `a_built_in_rule_says_the_authors_words_on_both_servers`, `serve_a_range_on_a_decimal` and `serve_at_most_places_on_a_decimal`. corvid-codegen-cl lib: 82 passed.

Not run: Windows; the whole workspace's tests. No program's behaviour changes, so there is no learnings entry.
