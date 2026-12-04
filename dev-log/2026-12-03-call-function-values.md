# 2026-12-03: A function held in a list, or returned by a call, can be called directly

**Fixed.** `fs[0]("ada")` and `make()("ada")` passed `corvid check`, then `corvid run` stopped with "call dispatch failed: call to `<indirect>` did not resolve to a tool, prompt, or agent". Lowering gave any call whose callee was not a name the kind `Unknown`. A program the checker accepts must run.

**How.**
- **A new call kind.** `IrCallKind::ClosureValue { signature }` covers a callee that is any function-valued expression.
- **The callee is the call's first argument.** So every walk over a call's arguments sees it with no change: effects, approvals, cost, ownership and type visits.
- **The interpreter** applies the closure to the remaining arguments.
- **Native and WebAssembly code** refuse it by name, as they refuse a closure held in a local. A native build of such a program runs on the interpreter, as before.

**Found on the way.** A record field holding a function, `handlers.welcome("ada")`, is read as a method call. The refusal (`E0240`) used to read "cannot call a value of type `no method `welcome` on type `Handlers``", one error nested inside another. It is now "`Handlers` has no method `welcome`", with the hint "`welcome` is a field holding a function, not a method: bind it first, `f = value.welcome`, then call `f(...)`".

Whether `value.field(x)` should call a function-valued field is a language design question, so it is left for a proposal.

**Tests:**
- `a_function_value_that_is_not_a_name_is_called_directly`: a list item, the result of a call, and a record field read into a name.
- `calling_a_function_field_as_a_method_says_how_to_call_it`.
- The error reference is regenerated.
