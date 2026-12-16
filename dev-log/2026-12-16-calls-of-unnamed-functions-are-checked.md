# A call of a function that is not a name is checked

2026-12-16. Fixes #733. Found while building calls of any function value in native code (part of #690).

## What was wrong

The checker checked a call in full when the callee was a name. When it was anything else, `steps[0](5)` or `make()(5)`, it checked the arguments on their own and gave up: the callee was never looked at, the arguments were not compared with the function's parameters, and the call had no type.

Each of these passed `corvid check`:

```corvid
numbers[0](5)        # numbers is a list of numbers
make()("five")       # the function takes an Int
steps[0](1, 2)       # the function takes one argument
return steps[0](5)   # an Int, from a function declared to return String
```

The first failed when run. The others ran until the wrong value met something that minded.

## What changed

A callee that is not a name is checked as any expression, and the call is then checked by the rule a call of a local holding a function already had. That rule was written inside the arm for a local; it is now one function, `check_function_value_call`, in `crates/corvid-types/src/checker/call.rs`, called from both. A function with no name is named in a message by its type.

The call's type is recorded, so the checked program carries the function's type at the call. Native code needs that to make the call; it is what the next step of function values builds on.

## Stability

This refuses programs that were accepted. Under [what may change](../docs/stability.md), behaviour that contradicts the reference is a bug and is fixed, and the release notes say so. The release notes have one editor, who has been told.

A program that was right keeps passing: the arguments and result of a right call fit, and a callee whose type is unknown stays lenient, as a local of unknown type does.

## What was tested and what was not

- `crates/corvid-types/src/tests/function_value_calls.rs`, three tests: the call has its result's type (a wrong return is refused, a right program passes); a wrong argument type and a wrong argument count are refused; a call of something that is not a function is refused. All three failed before the change, each with no error reported.
- The checker's 599 tests pass.
- The local gate over the workspace: see the pull request.
- Not tested: the exact words of the argument-count message for an unnamed function. They include the function's type, which today is written `function`; the change that writes it as `(Int) -> Int` is in another pull request (#707), whose own test holds the wording.
