# An undeclared alias in an expression is reported once

Market-readiness item 531, filed with 200a (#1393), which did the same for an alias in a type.

## What was found

The item said an undeclared alias in an expression "may still" get two errors. Tests written first showed it did not: on `main`, `other.thing(x)`, `other.Red`, `other.Shade(x)` and `other.LIMIT` each gave one error, "undefined name `other`" (E0301), from the resolver. The checker's paths in `import_call.rs`, `expr.rs` (`check_field`) and `call.rs` all give up silently on a receiver with no binding. What was wrong was which error: "undefined name" never says an import is missing. Two other places were wrong the same way:

- a variant in a pattern, `other.Red -> 1`, checked alone (no modules, as the type checker's own tests run it) said E0303, "checked alone, without the modules it imports", when the file imports nothing;
- `mock other.lookup(...)` gave E0301, though only an import can stand before that dot.

## The rule: an alias use or a field read

`root.member` with `root` declared nowhere is read by its member (`corvid_resolve::names_a_module_member`, the one place the rule is written, read by the resolver and named by the checker):

1. **A capitalized member** (`other.Red`, `other.Shade(x)`, `other.LIMIT`) names a type, a variant or a constant, which only a module has. It is an alias use: one E0304, "no import alias `other` in scope", whose help gives the import line.
2. **A lowercase member** (`other.thing(x)`, `point.area()`, `point.x`) is written the same whether `root` was meant as a module or a value, and Corvid has methods (`extend T:`) as well as module functions. It stays one E0301. For a call, the help adds "if `other` is a module, add `import "./path" as other` at the top of the file"; a field read keeps no help (held by the existing test that `booking.owner_email` in a route has none).
3. **Positions where only an import can stand** are alias uses whatever the member: the module of a `mock`, and a variant in a pattern (which the resolver already left to the checker).
4. `actor` is never an alias: it has its own error (E0301 with the signed-in person).

Capitalization already carries meaning in Corvid: a capitalized bare name in a pattern is a variant to test for, never a binding (`NotAVariant`). The rule leans on the same convention.

Considered and not chosen:

- **E0304 for every `root.member(...)` call**, as the item first suggested. `point.area()` with `point` undeclared would then be told "no import alias `point`", pointing an author who forgot a local the wrong way, which is the harm the item names.
- **E0301 for everything, with an import hint.** Leaves `other.Red`, which can only be a module's, without the specific error.

## What changed

- `corvid-resolve`: `names_a_module_member` (in `lib.rs`). In `resolve_expr`, a field read whose member is capitalized binds the root when something declares it, and otherwise records it in `Resolved::aliases_declared_nowhere` (alias and span of the qualified name) without an error; `resolve_mock_decl` does the same for the mock's module. A call `root.member(...)` with a lowercase member and an undeclared root gets E0301 with the import hint (`resolve_receiver_of_call`).
- `corvid-types`: `report_aliases_declared_nowhere` (in `import_call.rs`) reports each recorded use as E0304, once, at the start of checking. Reporting from the recorded list, not from `check_field` and `check_imported_call`, means every use the resolver left is reported exactly once, even in a position the checker might not visit, and keeps `expr.rs` (edited by another open pull request) untouched. `module_variant_pattern` reuses #1393's `file_imports_alias` (now `pub(super)`): checked alone, an alias the file never imports gets E0304, and E0303 stays for an alias the file imports.
- The failed-import filter in `check_imports` is unchanged: a failed import's alias is declared (an `Import` symbol), so it never reaches the recorded list, and its other errors are filtered as before.

## Tests

`crates/corvid-driver/tests/imports_with_no_file.rs`:

- `an_alias_never_imported_in_an_expression_is_reported_once_in_text` and `..._in_a_file`: a variant, a variant with fields, a constant, a variant in a pattern and a mock's module, each with and without an unrelated `std:ui` import; `other` gets exactly E0304, and `nowhere` in the same program still gets E0301. Both failed before the change (every expression case gave E0301; the mock gave E0301) and pass after.
- `a_lowercase_member_of_a_name_declared_nowhere_is_one_undefined_name`: `other.thing(x)` and `point.area()` give one E0301 with the import in its help; `point.x` gives exactly `undefined name `point`` with no help. Failed before (no help), passes after.
- `an_alias_whose_import_failed_is_not_reported_again_in_an_expression`: a missing file's alias used as a variant, a call and a constant gives only E0330. Passed before and after (a guard).

`crates/corvid-types/src/tests/mock_targets.rs`: `an_alias_that_names_no_import_is_reported_once` held the old answer (E0301 from the resolver, nothing from the checker); it now holds the new one (nothing from the resolver, one E0304).

## Tested and not tested

See the pull request for the commands and their results.
