# Function values in native code

**Status:** decided 2026-12-16. Slice 1 is built (2026-12-16); the later slices are on the [backend and AI roadmap](../backend-ai-roadmap.md). Part of issue #690 (`std:ui` is not built as native code).

## The problem

A function can be passed as a value. Under the interpreter any function value works. In native code (`corvid build`, and so a built server) only one shape does: a function that takes integers and returns an integer or a boolean, and whose body, when it is a lambda, does integer arithmetic. Everything else is refused and the program runs on the interpreter.

That stops the standard interface library from being built at all. `std:ui` has one function that takes a function value:

```corvid
public calc recover_view(result: Result<View, String>, render_error: (String) -> View) -> View:
    recovered = match result:
        Ok(content) -> content
        Err(reason) -> render_error(reason)
    return recovered
```

`render_error` takes a `String` and returns a record. Native code refuses it, and because a program is built whole, a page that imports `std:ui` cannot be served by a built server even when it never calls `recover_view`.

The integer-only shape was never the design. It was the first step, taken when the only callers were `map`, `filter` and `fold` on a list of integers.

## What is built today

Read from the code on 2026-12-16; nothing here is changed by this proposal until a slice says so.

- A function value is a counted heap object. Its first slot is the address of its code; the slots after it hold what a lambda captured. A named function used as a value gets the same object with no captures and a small function that forwards to the named one.
- The code is called with the object itself as its first argument and the call's arguments after it. Every argument is passed as a 64-bit integer.
- A captured list of integers is retained when the lambda is made and released by the object's destructor. Nothing else counted can be captured.
- A call of a function-typed name (`render_error(reason)`) is native only for the integer shape. A call of any other expression that yields a function (`handlers[0](x)`, `pick()(x)`) is never native.
- No rule says who retains and who releases a counted argument or result of a function value, because none can be passed.
- A weakness: the check that decides whether a program can be built natively accepts a named function used as a value whatever its type. A program that passes one of another shape is let through and then fails later with the message "declaration reference (imports/functions as values)", which is not a sentence a user should meet. Slice 1 closes it.

## The design

Nothing changes in the language. The same source that runs under the interpreter builds:

```corvid
import "std:ui" as ui

type Order:
    id: Int
    customer: String

calc order_failed(reason: String) -> ui.View:
    return ui.text("This order could not be shown: " + reason)

agent order_page(found: Result<ui.View, String>) -> ui.View:
    return ui.recover_view(found, order_failed)

agent order_rows(orders: List<Order>, vip: String) -> List<ui.View>:
    return orders.filter(o -> o.customer == vip).map(o -> ui.text(o.customer))
```

`order_failed` is a named function passed as a value (slice 1). The two lambdas take a record, one returns a record, and one holds `vip`, a string from the enclosing function (slices 2 and 4).

### Which function types are native

A function type is native when each parameter type and the result type is a type native code already passes to and returns from a named function. There is one question, "can a named function take and return this?", and a function value asks the same one. No second list is kept for function values.

The integer shape stays as a named subset, because the runtime's `map`, `filter`, `fold`, `any` and `all` for a list of integers are written against it.

### How it is called

As today: the function value first, then the arguments. Each argument and the result is passed in the machine type a named function uses for it, where today every argument is forced to a 64-bit integer. For the integer shape nothing changes.

### Who retains and who releases

A named function's parameters are each inferred to be borrowed or owned, and a direct call reads that from the function it calls. A call through a function value cannot: it does not know what it is calling. So a function value has one fixed rule, the same for every function value:

1. **An argument is given.** The caller hands over one reference for each counted argument and does not release it after the call. The code behind the value releases it, or passes it on.
2. **A result is given back.** The caller receives one reference to a counted result and owns it, exactly as from a named function.
3. **The function value itself is lent.** The caller keeps its own reference for the length of the call. The code behind it does not release it.
4. **A named function behind a value** is reached through its forwarding function, which passes each argument on as it came. That is already what a named function expects: with the ownership pass on (the default), a named function ends every parameter itself, moving it into what it returns or dropping it, one it never reads included. (Found building slice 1: what the pass infers as "borrowed" for a parameter changes what a direct caller does, not whether the function ends it.) (The older ownership path, where a named function left each count as it found it, was removed on 2026-12-17.)
5. **A lambda's parameters** are owned by the lambda's body and released when it ends, like the parameters of a named function.

This is the rule a direct call already follows, so a call through a value costs no retain or release a direct call would not make.

A failure inside the called code reaches the caller the way it does from a named function; the existing mark for a failed call is read after the call returns, and the arguments were already given, so nothing is released twice or left behind. The test for each slice runs under the runtime's leak count and holds it at zero, on the success path and on the failure path.

### What a lambda may hold and do

- **Hold:** any name from the enclosing function whose type native code can store in a record field. A counted value is retained when the lambda is made and released when the lambda is freed. This is the mechanism a captured list of integers uses today, with the type restriction removed. A lambda's captures are fixed when it is made: it holds the value, and a later rebinding of the name outside is not seen, which is what the interpreter does.
- **Do:** anything native code runs in a function body that is one expression. The body is checked by the same check as any other expression; the separate list of what an integer lambda may contain is retired once the general path runs the integer shape as fast (measured before it is removed).

### A named function as a value

Any named `calc` whose own signature is native can be passed. The check looks at the type where the name is used as a value, so a type native code does not pass is refused there, by its type, and never reaches the later failure.

An agent, a tool or a prompt named without a call is a compile error in the language today (`E0206`), on both tiers; to pass one, a program wraps the call in a lambda. This proposal does not change that. So a named function passed as a value is always pure, and a function value reaches an effect only through a lambda, whose body is checked like any other code.

### Where a function value may be called

Anywhere a call of a named function may be, including the body of a `match` arm, which is where `recover_view` calls its one.

### What stays refused, by name

Each is a refusal at build time that says what is not built and that the program runs on the interpreter. None degrades.

| Refused | Why | When |
| --- | --- | --- |
| A function value as a route's parameter, or in a value sent to or read from JSON, a table, a prompt or a tool | A function cannot be written down and read back. | The design; stays. |
| A function value handed to code outside Corvid | No type for it across that boundary. | Stays until typed interop asks for it. |
| `==` on function values meaning anything but "the same value" | Two functions cannot be compared by what they do. | The design; stays. |
| A lambda whose body is more than one expression | The language has no such lambda. | Not a native narrowing. |
| A function value that returns a stream | Streams from a function value have no owner rule yet. | Named on the roadmap with slice 3. |

## Alternatives considered

- **Infer borrowed or owned for a function value's parameters too.** Every function that could flow into one place would have to agree, which means a whole-program analysis that changes when any module changes. One fixed rule keeps separate modules separately checkable and costs a retain and a release.
- **Make a copy of `recover_view` for each function passed to it,** so no call goes through a value. It removes the question for functions known at build time and leaves it for every function value stored in a record or a list. Two mechanisms where one is enough; it can be added later as an optimization without changing what a program means.
- **Rewrite `std:ui` to avoid the function value.** It would leave every application's own function values refused, and it would change a public function. The weakness is in native code, so it is fixed there.
- **Every argument lent, none given.** The caller would release after the call, and the forwarding function would retain each argument before passing it to a named function, which ends its parameters itself: a retain and a release more on every call. Given is the rule a named function already has.
- **Keep a second list of what a lambda body may contain.** That is the copy that drifts: the list for integer lambdas already knows fewer expressions than the check beside it. One check.

## What each tier gains

- **Backend.** A built server runs the same handlers the interpreter runs when they pass functions: sort keys, validators, retry and fallback handlers, list transforms over records.
- **Interface.** `std:ui` builds as native code, so a page written with it is served by a built server with no second runtime. `recover_view` gives a page its error view from a typed `Result` in both servers alike. This is what issue #690 needs first.
- **AI.** Nothing new is exposed. A function value is not an action: an assistant cannot discover or call one, and it cannot be sent to a model. What it does is make an agent's own code (which already may pass functions under the interpreter) run the same in a built server, with the effects, approvals and budgets of what it calls applied as in a direct call: a named function passed as a value is a pure `calc`, and a lambda's body is checked and compiled like any other code.
- **Across tiers.** The compiler already checks a function value's type where it is passed. Changing `render_error` to take a typed error instead of a `String` points at every page and handler that passes one.

## Stability

No working program changes its result. Programs that were refused native code and ran on the interpreter now build. The refusal messages that remain keep their error meaning. The rule of [what may change](../stability.md) that applies is "a change to what a correct program does is never silent"; none is made.

## Slices

1. **A named function as a value, with any native signature, called by name.** Built 2026-12-16. The one question for function types (`native_function_type`); the fixed rule above for arguments and results; a function-typed parameter on a `calc` or `agent`; the call allowed in a `match` arm; a function that returns nothing; the check refusing a named function of a type native code does not pass, where it is used and by its type. Proof: `crates/corvid-codegen-cl/tests/parity/function_values.rs` runs `recover_view`'s shape and seven other programs on both tiers with the leak count at zero, on the default ownership path and the older one; two tests in `crates/corvid-driver/src/native_ability.rs` hold the accepted shape and the refusal's words.
2. **Lambdas with any native signature, holding any storable name, with any native one-expression body.** The integer lambda list retired after measuring. Retired 2026-12-20 ([dev-log](../../dev-log/2026-12-20-one-way-to-lower-a-lambda.md)): within 2% on a number lambda called by name, and no call at all for one passed to a list method.
3. **Calling any expression that yields a function** (`handlers[i](x)`, `pick()(x)`), and function values stored in records and lists and returned from functions.
4. **`map`, `filter`, `any`, `all` and `fold` on lists of any native element** with a function value. Decided while building (2026-12-16): each is written out by the compiler as the loop it is, in a function it adds to the program, and not as five more runtime helpers beside the integer ones. A helper in the runtime would call the function through one fixed signature, which is wrong for a function that takes or returns a `Float` or a `Bool`, and it would need its own rules for retaining and releasing each element, the copy this proposal set out to avoid. A loop in the program's own terms is analysed and lowered like any other code, so there is one rule. The loop runs over a copy of the list taken first, as the interpreter's does. The integer helpers stay: measured on 2026-12-16, the loop takes about 2.3 times as long on a list of 100,000 numbers (the numbers and how they were taken are in the step's dev-log entry).

Out of scope: copying a function per function value passed to it (an optimization, later); function values across the boundary to other languages.

## What else in `std/ui.cor` native code refuses

Read against the native check on 2026-12-16. Read, not run: a program is refused at the first thing found, so this list is from reading every construct in the file against the check, and the proof that it is complete is `std:ui` building.

| In `std/ui.cor` | State |
| --- | --- |
| A parameter of type `(String) -> View` and the call of it in a `match` arm (`recover_view`) | Refused. Slice 1. |
| `.join` on a list of strings (four places) | Built; in review as its own change. |
| `.unwrap_or` on the `Option` a map lookup gives, and on the `Result` from `.parse_int()` (three places, in the record-state helpers) | Refused: no native `unwrap_or` exists for either. Its own item on the roadmap. |
| `.to_json()` on a list of strings (one place) | Believed native; not confirmed by running. |

Everything else the file uses (records made by position, string methods, `append`, `length`, map `keys` and lookup, slicing, list `+`, loops over lists and over a string, rebinding) is native today.
