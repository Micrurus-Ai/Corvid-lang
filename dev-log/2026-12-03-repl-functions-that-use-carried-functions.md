### A REPL function may call a function carried as its source

RC-1 carries a lambda bound at the prompt that calls a declaration as its source, declaring it again each turn. A second lambda that calls the first was refused: "it captures `notify`, which is carried as its source; capturing such a function is not supported yet". Now it is carried too.

**Now:**
- **A snapshot of each function it uses.** `twice = fn (x: String) -> notify(notify(x))` carries a copy of `notify` as it was when `twice` was made: its source and the values `notify` itself captured, under a hidden, numbered name (`__repl_uses1_notify`). `twice`'s source is rewritten to call that name, found by the local each read or call names, not by matching text. Each later turn declares the snapshot just before `twice` (`declaration_order`). The turn's effect, approval and cost checks therefore see both functions' calls.
- **The meaning a closure has.** Binding `notify` to another function later leaves `twice` as it was, just as a closure passed along as a value would be. `a_carried_function_keeps_the_function_it_used` checks this, including the snapshot's own captured `mark`.
- **Errors in the person's text.** A carried line's columns map back through each rename (`typed_column`), so an error shows the lambda as typed. A snapshot's errors are shown under `<carried `pay`, as `pay_twice` uses it>`, never under the hidden name.

**Decisions:** two simpler forms were considered and rejected. Re-declaring the used function under its own name ahead of the user breaks once that name is bound again, because the later binding changes the first function's meaning or leaves the two functions in an order that cannot be resolved. Passing it to a maker as a function-typed parameter hides its calls from the turn's checks, because a function type carries no effect row; that was the reason RC-1 carries source at all. A turn is one statement, so a function made in the same turn cannot be captured, and no code is written for that case.

**Still refused:** a function inside a record, list or option that calls a declaration. It is filed first in its roadmap section.

**Proof:** `a_function_that_calls_a_carried_function_is_carried`, `a_carried_function_keeps_the_function_it_used`, `a_used_carried_function_is_still_checked` (E0101 in the snapshot's own text once the tool it reaches becomes `dangerous`), and `a_carried_column_maps_back_through_each_rename`.
