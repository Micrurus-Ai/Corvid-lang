# Function values in native code

**Status:** decided 2026-12-16. Slice 1 is being built; the later slices are on the [backend and AI roadmap](../backend-ai-roadmap.md). Part of issue #690 (`std:ui` is not built as native code).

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
4. **A named function behind a value** is reached through its forwarding function, which turns rule 1 into what the named function expects: a parameter it owns is passed through; a parameter it borrows is passed and then released by the forwarding function after the named function returns.
5. **A lambda's parameters** are owned by the lambda's body and released when it ends, like the owned parameters of a named function.

This is the rule a direct call uses for a function whose parameters are all owned. It costs one retain and release more than a borrowed call would where the argument was a name the caller goes on using. That is the price of not knowing the callee, and it is paid only at a call through a value.

A failure inside the called code reaches the caller the way it does from a named function; the existing mark for a failed call is read after the call returns, and the arguments were already given, so nothing is released twice or left behind. The test for each slice runs under the runtime's leak count and holds it at zero, on the success path and on the failure path.

### What a lambda may hold and do

- **Hold:** any name from the enclosing function whose type native code can store in a record field. A counted value is retained when the lambda is made and released when the lambda is freed. This is the mechanism a captured list of integers uses today, with the type restriction removed. A lambda's captures are fixed when it is made: it holds the value, and a later rebinding of the name outside is not seen, which is what the interpreter does.
- **Do:** anything native code runs in a function body that is one expression. The body is checked by the same check as any other expression; the separate list of what an integer lambda may contain is retired once the general path runs the integer shape as fast (measured before it is removed).

### A named calc or agent as a value

Any named `calc` or `agent` whose own signature is native can be passed. The check looks at the type where the name is used as a value, so a shape that is not native is refused there, by name, and never reaches the later failure.

A tool or a prompt is not a function value in the language today and this proposal does not make one.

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
- **Every argument lent, none given.** The caller would release after the call. A lambda that stores or returns its argument would then retain it first, so the count of operations is the same in the common case, and the forwarding function for a named function with an owned parameter would need an extra retain. Given was chosen because it is the rule a named function with no inference already has.
- **Keep a second list of what a lambda body may contain.** That is the copy that drifts: the list for integer lambdas already knows fewer expressions than the check beside it. One check.

## What each tier gains

- **Backend.** A built server runs the same handlers the interpreter runs when they pass functions: sort keys, validators, retry and fallback handlers, list transforms over records.
- **Interface.** `std:ui` builds as native code, so a page written with it is served by a built server with no second runtime. `recover_view` gives a page its error view from a typed `Result` in both servers alike. This is what issue #690 needs first.
- **AI.** Nothing new is exposed. A function value is not an action: an assistant cannot discover or call one, and it cannot be sent to a model. What it does is make an agent's own code (which already may pass functions under the interpreter) run the same in a built server, with the effects, approvals and budgets of the functions it calls applied inside them as in a direct call, because the forwarding function calls the same compiled function.
- **Across tiers.** The compiler already checks a function value's type where it is passed. Changing `render_error` to take a typed error instead of a `String` points at every page and handler that passes one.

## Stability

No working program changes its result. Programs that were refused native code and ran on the interpreter now build. The refusal messages that remain keep their error meaning. The rule of [what may change](../stability.md) that applies is "a change to what a correct program does is never silent"; none is made.

## Slices

1. **A named function as a value, with any native signature, called by name.** The one question for function types; the fixed rule above for arguments and results; the forwarding function for borrowed parameters; a function-typed parameter on a `calc` or `agent`; the call allowed in a `match` arm; the check refusing a non-native named function used as a value where it is used. Proof: `recover_view` written out in a test program runs natively and matches the interpreter on both arms, with the leak count at zero; a refused shape is refused by name.
2. **Lambdas with any native signature, holding any storable name, with any native one-expression body.** The integer lambda list retired after measuring.
3. **Calling any expression that yields a function** (`handlers[i](x)`, `pick()(x)`), and function values stored in records and lists and returned from functions.
4. **`map`, `filter`, `any`, `all` and `fold` on lists of any native element** with a function value, in the runtime, beside the integer ones.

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
