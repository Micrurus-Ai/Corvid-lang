# A named function passed as a value runs in native code

2026-12-16. Part of issue #690; the first slice of [function values in native code](../docs/proposals/function-values-in-native-code.md).

## What changed

Native code ran a function value only when it took integers and returned an integer or a boolean. It now runs a named `calc` passed as a value whatever it takes and returns, as long as a named function could take and return those types, and calls it through the name it was passed under, in a `match` arm too. That is the shape of `std:ui`'s `recover_view`:

```corvid
calc recover(result: Result<View, String>, render_error: (String) -> View) -> View:
    recovered = match result:
        Ok(content) -> content
        Err(reason) -> render_error(reason)
    return recovered
```

- `corvid_codegen_cl::native_function_type` is the one question: each parameter is a value a named function can take, the result one it can return, or nothing. The type questions that asked for the integer shape (is it a native value, is it counted, its machine type, its equality, its type record) ask this one. The integer shape stays as the subset the list helpers and lambdas are written against.
- The code behind a function value is called with each argument in the machine type a named function takes it in, where every argument was forced to a 64-bit integer.
- Who releases what is one rule: each counted argument is given, a counted result is given back, the value itself is lent. The ownership analysis now reads a function value's arguments as given.
- The native check refuses a named function of a type native code does not pass where it is used as a value, and a call of one, by its type: "program uses a function of type `(Map<Int, Int>) -> Int` as a value, which native code does not run yet; it runs on the interpreter (`corvid run --target interp`)".

Lambdas are unchanged: still the integer shape. They are the next slice.

## What building it showed

The proposal said the forwarding function for a named function would release what the named function only borrowed. That is wrong, and a test showed it: a value released twice. With the ownership pass on, a named function ends every parameter itself. It moves it into what it returns or drops it, one it never reads included. What the pass infers as "borrowed" changes what a direct caller does, not whether the function ends the parameter. So the forwarding function passes each argument on as it came and releases nothing. On the older path (`CORVID_DUP_DROP_PASS=0`) a named function leaves counts as it found them, and there the forwarding function releases. The proposal is corrected.

The proposal also said a named `calc` or `agent` could be passed. Only a `calc` can: an agent, tool or prompt named without a call is `E0206` on both tiers. Corrected.

## What was found and made stronger

- **A parallel arm released its parent's value twice.** The same misreading of "borrowed" was in `lowering/parallel.rs`: an arm passed the parent's own reference to an agent for a parameter inferred as borrowed, and an agent that never read a text argument dropped it. The binary stopped with "corvid_release on already-freed allocation". Fixed in its own commit, with `an_arm_whose_agent_ignores_its_argument_leaves_the_parents_value_whole`.
- **A function type was named `function` in every message.** The one renderer of a type now writes `(String, Int) -> View`. Its own commit, with a test.
- **The native check let a named function through whatever its type,** and the build failed later with "declaration reference (imports/functions as values)". Closed by this slice.
- **On the older ownership path no `parallel:` test passes** (seven fail before and after this change). Not fixed: that path is off by default and kept for comparison. Filed on the roadmap under the function values item, so it is either repaired or removed and not left looking supported.

## What was tested and what was not

Tested:
- `crates/corvid-codegen-cl/tests/parity/function_values.rs`: eight programs, each on the interpreter and as a built binary with the allocation count checked. Both arms of `recover`; an argument that is a name used again, a value made for the call, and a name used for the last time; a function that returns its argument, one that reads it, one that ignores it; lists and records with numbers beside them; a function that returns nothing; the integer shape with `map`. Five failed before the change (the function-typed parameter was refused).
- The same eight on the older ownership path, by hand with `CORVID_DUP_DROP_PASS=0`: all pass. This is not run in CI.
- Two tests in `native_ability.rs`: the accepted shape, and the refusal's exact words.
- The parallel arm test failed before its fix with the double release and passes after.

Not tested:
- `std:ui` itself building. It is still refused: by `.join` until that change lands, then by `.unwrap_or`.
- A failure inside a function value with counted arguments. A named function passed as a value is a pure `calc` and raises no outage; a refinement failing on a parameter of one, reached through a value, is not covered.
- A function value kept in a record or a list. The type questions now answer yes for one of any native function type, as they did for the integer shape, but no test stores one, and calling one read back out of a record is the third slice and is refused.
