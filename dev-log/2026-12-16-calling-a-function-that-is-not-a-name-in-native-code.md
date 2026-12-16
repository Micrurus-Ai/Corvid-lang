# Calling a function that is not a name, in native code

2026-12-16. The third step of [function values in native code](../docs/proposals/function-values-in-native-code.md), part of #690.

## What changed

A built binary called a function value only through a name: a parameter or a local. It now calls one wherever it is read: an item of a list, the result of a call, in a `match` arm too.

```corvid
calc make(mark: String) -> (String) -> String:
    return text -> text + mark

agent main() -> String:
    steps = [double, square]
    return make("!")("a") + steps[0](5).to_string()
```

Function values kept in records and lists and returned from functions already built after the first step, because the one question for function types (`native_function_type`) is what records, lists and results ask. What was missing was the call.

## How

The checked program writes such a call with the callee as its first argument. The lowering (`lowering/expr/mod.rs`) lowers every argument, the callee among them, loads the code's address from the callee and calls it with the callee first, as a call through a name does. The proposal's rule holds unchanged: each argument is given, the result is given back, the function value is lent. The one difference from a call through a name is who holds the function value: here it is a reference this call made, so it is released when the call returns.

A `match` arm may hold such a call by the rule it already had for a call through a name (`result_match.rs`). The native check in the driver asks the same question as the lowering and refuses a function type native code does not pass by its type.

## What it needed first

The checker did not check a call whose callee is not a name, so the call carried no type and native code could not know how to make it. That was fixed on its own (#733). This step builds on it.

## Still refused, by name

- A record's function field called in place, `page.render(x)`: the checker reads that as a method on both tiers and says to bind the field first (`render = page.render`). Nothing native about it.
- A function value that returns a stream, as the proposal says, until it has an owner rule.

## What was tested and what was not

- Five programs added to `crates/corvid-codegen-cl/tests/parity/function_values.rs`, each run on the interpreter and as a built binary, comparing the answer and the allocation count: functions read from a list; a function kept in a record's field and one a call returns, called twice; lambdas in a list that hold text, called more than once; a returned function that takes and gives a record; a call of a list's item in a `match` arm.
- All 24 function value and lambda tests pass on the default ownership path and with `CORVID_DUP_DROP_PASS=0`.
- `a_call_of_a_function_that_is_not_a_name_is_native` in `crates/corvid-driver/src/native_ability.rs`.
- One program run through `corvid run --target native` and `--target interp` by hand: 37 on both.
- Not tested: the refusal by type for such a call. A program that reaches it is refused earlier for the map it has to build; the line is the same one a call through a name uses, which has its test.
- Not tested: a call of an unnamed function whose body fails part way.
