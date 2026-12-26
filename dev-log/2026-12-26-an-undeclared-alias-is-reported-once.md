# An undeclared alias in a type is reported once

Market-readiness item 200a, filed with item 200 (#938).

## What was wrong

A type written with an alias the file never imports, `calc t(a: other.Amount) -> Int`, was reported twice at the same place:

- the resolver sent the alias of every qualified type to `resolve_ident`, which said "undefined name `other`" (E0301);
- the checker's `qualified_type_ref_to_type` said "no import alias `other` in scope" (E0304) when the file had a Corvid import, or, with no import at all, "`other.Amount` names something in an imported module, but this file was checked alone" (E0303).

With no import, the pair was worse than a repeat: E0303 tells the author the imports were not read, when the file imports nothing.

## What changed

- `corvid-resolve` (`resolve_type_ref`): the alias of a qualified type is bound when something declares it, and is not reported when nothing does. The checker always reports a qualified type it cannot place, so the alias is never left with no error.
- `corvid-types` (`qualified_type_ref_to_type`): checked with no modules, an alias the file does not import gets E0304, as it does with modules. E0303 stays for an alias the file imports but whose module was not read (the checker called on one file alone). The test `file_imports_alias` reads the symbol table's `DeclKind::Import`.
- The failed-import filter in `check_imports` is unchanged: an alias whose import failed still gets only the load error (held by `a_missing_file_only_explains_its_own_alias` and `an_import_needing_a_file_is_reported_once_for_all_uses`).

## Decisions

- **Keep E0304, drop E0301.** E0304 names the import statements, which is where the fix goes. "Undefined name" does not say that `other` was meant as an alias.
- **Drop it in the resolver, not filter it in the driver.** A filter after the fact would be a second place that knows which errors overlap, and every entry point (the REPL, the language server, each compile function) would need it. The resolver not reporting it covers them all.
- **A declared name that is not an alias** (`total.Amount` where `total` is a `calc`) already got E0304 alone (the resolver binds `total`); with no import it got E0303, and now gets E0304. Held by the new file test.

## Tests

- `crates/corvid-driver/tests/imports_with_no_file.rs`: `an_alias_never_imported_is_reported_once_in_text` and `an_alias_never_imported_is_reported_once_in_a_file`. Each checks, with a `std:ui` import and with no import, that `other` gets exactly E0304 and that `return nowhere` in the same program still gets E0301. Both failed before the change (the `other` assertion, at line 135) and pass after.
- `crates/corvid-types/src/tests.rs`: `a_qualified_type_with_an_alias_never_imported_says_so_when_checked_alone`: the resolver reports nothing and the checker reports one E0304.

## Tested

In WSL:

- `cargo test -p corvid-driver --test imports_with_no_file`: 2 failed before the change, `test result: ok. 9 passed` after.
- `cargo test -p corvid-resolve -p corvid-types --lib`: `ok. 48 passed` and `ok. 750 passed`.
- `cargo test -p corvid-driver --lib` (includes the error reference): `ok. 318 passed`; and the driver test files `imported_sum_types`, `model_imports`, `module_qualified_variants`, `modules_across_files`, `language_model_imports`, `records_inside_imported_types`, `an_unknown_type_is_one_error`, `syntax_errors_stand_alone`, `imported_call_results`, `reranker_imports`, `speech_model_imports`, `tokenizer_imports`: all passed (some have no tests without their features).

## Not tested

- The REPL and language server crates were not run; no test there asserts the old pair (searched for "undefined name" and E0301).
- Native code is unaffected (a compile error, before code generation), so nothing was built.

## Still open

- The same alias written in an expression (`other.thing(x)`, a variant `other.Red`) was not looked at here; whether it also gets two errors is unchecked.
