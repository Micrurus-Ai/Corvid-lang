# A blank form draws a record from another file

**Date:** 2026-12-18. Readiness item 15b, issue #988.

## What was wrong

`form_for(target, label)` refused a target whose record was imported from another module, and a record of this module with a field whose type was imported. Both refusals were the checker's (`checker/form.rs`), written as a narrowing "until a running form can look up another module's types".

The running form could already do that. Since #878 the drawing (`corvid_runtime::browser_forms::blank_form`) finds a record by its id in the merged program, on the interpreter and in a built program, and #903 holds that two files' records each draw their own fields. What was missing:

1. The checker recorded a blank form's record as a local id (`blank_forms: HashMap<Span, DefId>`), which an imported record does not have.
2. Lowering passed that id through as it was, without mapping it into the merged program. A blank form written inside an imported module would have carried its module's local id. Not seen in a program, but the same mapping covers it.
3. The drawing's `kind()` read a choice field only as `Type::Struct`. In the root file, a field typed by an imported choice stays `Type::ImportedStruct`, so it fell through to "invalid".

## What was built

- The checker records the blank form's record as its type, local or imported, and no longer refuses either case.
- Lowering maps that type to the record's id in the merged program with `remap_struct_type`, the one mapping lowering already uses for imported records.
- `kind()` finds an imported choice by its id in the merged program, as it finds a local one. This is the one place a field becomes a control, so a form with values gets it too.

## Tested

On Ubuntu 24.04 (WSL2):

- `native_forms::a_form_for_an_imported_record_is_drawn_alike_on_both_tiers`: a two-file program draws four forms, a blank action form and a blank route form for an imported record, and a blank and a filled form for a local record with an imported choice field. It runs on the interpreter and as a built binary, which must agree and release every allocation. It failed before the change, on the checker's refusal, and passes after.
- Passed: the rest of `native_forms` (5 in all), `blank_forms` (6), the checker's tests (617), and the IR tests (45). This line first also named the runtime's `browser_forms` tests: the filter used matched none, so none ran. Corrected in #1001.
- `verify --corpus tests/corpus` exits 1 on the deliberate `should_fail/tier_disagree.cor` only.

Not tested:

- Whether the filled form with an imported choice field failed at run time before the `kind()` change. The new test reached the checker's refusal first, and it was not run again with only the `kind()` change set aside.
- A blank form written inside an imported module.
