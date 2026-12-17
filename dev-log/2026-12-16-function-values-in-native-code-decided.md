# Function values in native code: the design

2026-12-16. Part of issue #690.

## What was decided

Native code runs a function value only when it takes integers and returns an integer or a boolean. `std:ui`'s `recover_view` takes a `(String) -> View`, so no program that imports `std:ui` builds as a server. The [proposal](../docs/proposals/function-values-in-native-code.md) widens function values to every type a named function can take and return, in four slices.

The decisions, with the reason for each:

- **One question for types.** A function type is native when a named function could take and return each of its types. No second list for function values, which is the copy that would drift.
- **One fixed rule for counted values.** A call through a value cannot know whether the code behind it borrows or owns a parameter, so every counted argument is given (the callee releases it), a counted result is given back, and the function value itself is lent for the call. A named function behind a value is reached through its forwarding function, which releases after the call what the named function only borrowed. Inferring per function value was rejected: it needs the whole program and breaks separate checking of modules.
- **Fix native code, not `std:ui`.** Rewriting `recover_view` would leave every application's own function values refused and change a public function.
- **Nothing new reaches an assistant.** A function value is not an action and cannot be sent to a model.

## What was found

- The native check accepts a named function used as a value whatever its type. A shape that is not native passes the check and the build fails later with "declaration reference (imports/functions as values)". The first slice refuses it where it is used. On the roadmap under the function values item.
- Native code has no `unwrap_or` for `Option` or `Result`; `std/ui.cor` uses it in three places. Filed on the roadmap as its own item.

## What was tested and what was not

This change is a proposal and two roadmap items; no code changed and nothing was run. The list of what `std/ui.cor` uses that native code refuses was made by reading the file against the check, by a read-only pass over the code whose main claims I checked against the source (the callback's layout and call, the two predicates, the absence of `unwrap_or` in the code generator and the check). It was not confirmed by building `std:ui`; whether `.to_json()` on a list of strings is native is marked as not confirmed in the proposal.
