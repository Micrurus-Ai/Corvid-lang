# Lambdas of any type in native code

2026-12-16. The second step of [function values in native code](../docs/proposals/function-values-in-native-code.md), part of #690.

## What changed

A built binary ran a lambda only when it was integer arithmetic over numbers and lists of numbers. It now runs a lambda that takes, holds and returns any type native code passes: text, records, lists, results, nothing.

```corvid
agent main() -> String:
    mark = "!"
    return recover(Err("gone"), reason -> View("<p>" + reason + mark + "</p>")).html
```

## How

The body of such a lambda is lifted, before the ownership analysis runs, into a function the compiler makes (`outage_lift.rs`), whose parameters are the names the body reads: the lambda's own and the ones it holds. What is left of the body is one call of that function with names for arguments. So the body's counted values are retained and released by the one rule every function has, instead of by rules written again for lambdas.

The code behind the lambda (`lowering/expr/callback.rs`) declares each parameter with its real layout, loads what it holds, and makes that one call. Each read takes a reference of its own, as the fix for a held list set up, and the function called ends every parameter it is given. A counted argument given to the lambda is released when the body is done, and also when the body is skipped because a failure is already being carried.

An integer lambda is lowered in place as before. `native_lambda_locals` in the code generator answers for both, and the native check in the driver asks it, after lifting, as lowering does.

## Decisions

- **Lift, not a second lowering.** The other way was to teach the lambda's lowering to retain and release every kind of value. That is a second copy of the ownership rules, and the ownership pass does not walk a lambda's body, so it would be a copy with no analysis behind it. Lifting gives one rule.
- **A lambda's own parameters are not the enclosing function's.** The analysis where the lambda is made now leaves them out of the body's reads (`dataflow/cfg.rs`). Before, a lifted body's call read them as locals of the enclosing function, which scheduled a release for a name that function never had.

## What the proposal asked for and this does not do

The proposal's second step ends with retiring the separate list of what an integer lambda may contain, after measuring. That is not done: an integer lambda is still lowered in place by that list, and only the lambdas it does not cover are lifted. Lifting an integer lambda adds a call on every use, inside `map` and `filter` loops, and nothing here measured that. The step stays open on the list until it is measured and either retired or kept with the number.

## Found on the way

- **A lambda bound to a name with no type written has unknown types.** `loud = text -> text + mark` runs on the interpreter, which needs no types. Native code needs them. It is refused, and the refusal now says what to write; the first wording named the type as `(<unknown>) -> <unknown>`. Stronger would be the checker working the type out from the calls of the name. To be filed on the backend and AI list under the function values item, with this slice's tick, once the proposal's change that adds the item is on main.
- **`map` and the other list methods take a lambda only on a list of numbers.** `names.map(name -> name + mark)` on a list of text is refused by name. This is the proposal's third step.

## What was tested and what was not

- Six programs added to `crates/corvid-codegen-cl/tests/parity/function_values.rs`, each on both tiers with the allocation count: a lambda rendering the error arm of a `match`; lambdas holding text, a record and a list; lambdas bound to names and called several times; lambdas taking a record and a list, and returning a list; a lambda whose body calls an agent; a lambda that gives nothing back.
- All of them, and the existing lambda, function value and `unwrap_or` tests, also pass with `CORVID_DUP_DROP_PASS=0`, run by hand.
- Three tests in `crates/corvid-driver/src/native_ability.rs`: a lambda over text and records is native; a lambda of a type native code does not pass is refused by its type; a lambda bound with no type written is refused saying what to write.
- Three programs run through `corvid run --target native` and `--target interp` by hand: the one above answers the same on both; the two refusals read as written.
- Not tested: a lambda of a wider type whose body fails part way while holding counted values. The failure tests that exist use integer lambdas.
- Not tested on Linux or Windows here; CI runs both.
