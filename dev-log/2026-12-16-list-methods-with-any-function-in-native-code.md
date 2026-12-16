# `map`, `filter`, `any`, `all` and `fold` with any function, in native code

2026-12-16. The fourth step of [function values in native code](../docs/proposals/function-values-in-native-code.md), part of #690.

## What changed

A built binary ran these five list methods only on a list of numbers with a function of numbers. It now runs them on a list of anything native code holds, with any function value native code passes: a lambda, a named function, one read from a list.

```corvid
agent main() -> String:
    mark = "!"
    names = ["ada", "bo"]
    loud = names.map(name -> name + mark)
    return loud[0] + loud[1] + names.filter(name -> name.length() > 2).length().to_string()
```

## The decision, and what it departs from

The proposal said these would be runtime helpers beside the integer ones. Building it showed two things wrong with that:

- A helper in C calls the function through one fixed signature. A function that takes or returns a `Float` or a `Bool` has a different one, so each helper would need a version per shape, or the wrong call.
- A helper has to retain and release each element itself, by rules written for it. That is the second copy of the ownership rules this proposal exists to avoid.

So the compiler writes each method out as the loop it is (`list_transform_loop.rs`), in a function it adds to the program, and the call of the method becomes a call of that function (`outage_lift.rs`). `map` is "start an empty list, add `f(item)` for each item, give it back"; the others are as plain. The ownership analysis, the failure expansion and the lowering see ordinary code. The proposal's text is changed to say so.

The loop runs over a copy of the list taken before the first call. The interpreter's does (`items = list.iter_cloned()`), so a function that adds to the list it is mapping sees the list as it was, on both.

The integer helpers stay for a list of numbers with an integer function, because the loop is slower there. Measured on 2026-12-16 on an Apple M3, with a release build of the compiler: one program that builds a list of 100,000 numbers and then, 300 times, maps it, filters the result and folds what is kept, each with an integer lambda. Built once as it is (the helpers) and once with the loop forced for the same calls by a switch that existed only for the measurement. Ten runs of each binary, wall-clock for the whole process:

| Build | Fastest | Slowest |
| --- | --- | --- |
| Integer helpers | 0.07 s | 0.08 s |
| Compiler-written loop | 0.16 s | 0.23 s |

Both give the same answer. The loop takes about 2.3 times as long. What it does that the helpers do not: it copies the list before the first call, grows its result one item at a time, and calls a lifted lambda's body as a function of its own. None of these was measured apart. So the helpers are kept, with this number as the reason, and the roadmap item names the loop's cost as work to do: size the result once, skip the copy when the function cannot reach the list, and let the lifted body be inlined.

## Found on the way

- The lifting pass made each agent inline. Adding a second kind of made agent would have copied the dozen fields; both now go through one function, `Lifter::add`.
- On the older ownership path (`CORVID_DUP_DROP_PASS=0`) the 18 parity tests that use `parallel:` or a fan-out fail because native code refuses those there by name ("compiles natively only under the unified ownership pass"). That is a refusal, not a break. The roadmap line added with the first step calls it tests that fail; it should say the older path refuses them and the tests do not skip. To be corrected with this step's roadmap edit.

## What was tested and what was not

- Four programs added to `crates/corvid-codegen-cl/tests/parity/function_values.rs`, each run on the interpreter and as a built binary, comparing the answer and the allocation count: `map` and `filter` on a list of text with a lambda that holds text; `map` on a list of records with a named function and with a lambda; `any`, `all` and `fold` on a list of text; all of them on an empty list.
- The whole parity suite, 361 tests, passes on the default ownership path. On the older path 343 pass and the 18 that fail are the refusals above, none of them from this change.
- `list_methods_with_a_function_on_a_list_of_text_are_native` in `crates/corvid-driver/src/native_ability.rs`.
- The measurement above: ten runs of each of two binaries, on one machine, on one day.
- One program run through `corvid run --target native` and `--target interp` by hand: `ada!bo!1` on both.
- Not tested: a function that changes the list while it is mapped (the copy is there for it; no test holds it). A function that fails part way through a `map`. A list of `Float` or `Bool` with a function.
