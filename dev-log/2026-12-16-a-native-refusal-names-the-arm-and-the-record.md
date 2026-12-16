### A native refusal names the match arm, and a record by its name

**Why.** `corvid build` refused `std:ui` with "this match pattern or arm requires the interpreter (in `recover_view`)". It named no pattern and no arm, and I misread it as "native code runs no `match` on a `Result`", which is wrong and went into a roadmap item before I read the rule itself (issue #690). A message that names nothing sends its reader to the wrong place.

**What changed.**
- `corvid_codegen_cl::result_match::why_not_native` says why a `match` is not one `supports_match` takes: the matched type, the arm by its pattern (`Err(...)`), whether it is the pattern, the guard or the body, and what the innermost expression there is ("calls a function passed as a value"). It asks the same `pattern_supported` and `operand_supported` the rule asks, so it cannot disagree with it.
- The refusal now reads: "program has a `match` on `Result<View, String>` whose `Err(...)` arm calls a function passed as a value in its body, which native code does not run in a `match` arm yet; it runs on the interpreter (`corvid run --target interp`)".
- In its own commit: a refused method named a record as `struct` ("`reverse` on `List<struct>`"). It is named as declared now (`List<Note>`), through `corvid_ir::type_name_among`, the one renderer.

**Tested.** Two unit tests in `native_ability.rs`, each failing before its change: one holds the whole sentence for the `recover_view` shape, one holds `List<Note>`.

**Not tested.** The other words `expression_words` can give (a lambda, a nested `match`, a list) have no test each; only the function-value case, which is the one `std:ui` meets.
