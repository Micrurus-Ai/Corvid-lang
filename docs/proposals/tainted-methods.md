# Built-in methods on untrusted values

Status: proposed 2026-12-05, backend and AI session. No new syntax, so nothing for the frontend parser.

## The problem

A value from an untrusted source has type `Tainted<T>`: a fetched page, an inbound message, a model's answer about either. Taint is contagious through operators and prompts, and a tainted value cannot parameterize a dangerous call without an explicit `trusted(...)`. That is how the compiler catches prompt injection.

A built-in method on a tainted value is refused:

```corvid
page = fetch_page(url)            # Tainted<String>
title = page.trim().to_upper()    # error: unknown method `trim` on `Tainted<String>`
```

So untrusted text can be passed along and compared after `trusted(...)`, and little else. To trim it, split it or measure it, the author must write `trusted(page).trim()`, which declares the page trusted in order to do something that has nothing to do with trust. That teaches the wrong habit: `trusted(...)` becomes the way to call a method, and the one greppable place where a person vouches for a value stops meaning anything.

Grounded values had the same gap until 2026-12-04 ([grounded methods](grounded-methods.md) GM-1). Found 2026-12-05 while writing a native test for tainted text.

## The design

**A pure built-in method on `Tainted<T>` is the method on `T`, and its result is tainted.** A tainted argument taints the result too.

```corvid
page = fetch_page(url)                 # Tainted<String>
title = page.trim().to_upper()         # Tainted<String>
long = page.length() > 2000            # Tainted<Bool>
greeting = "Dear NAME".replace("NAME", sender)   # Tainted<String>: sender is tainted
```

- **The rule is the operator rule.** `page + "!"` is already `Tainted<String>`. A method reads its receiver and arguments as an operator reads its operands, so it follows the same law. One sentence covers both.
- **`trusted(...)` stays the only way out.** No method returns the plain value. There is no counterpart to `unwrap_discarding_sources()`, because `trusted(expr)` already is that, and it is deliberately not a method: it reads as a statement about the value, at the front of the expression.
- **A tainted `Bool` decides a branch, and a dangerous call cannot be chosen by one.** `if page.length() > 2000:` is refused today, because `Tainted<T>` is never assignable to `T`. Keeping that refusal would put `trusted(...)` on every branch over untrusted input, which is the noise this proposal removes. Allowing it with nothing else would leave a hole: taint guards what data reaches a dangerous call, not whether the call runs, so `if page.contains("urgent"): pay(boss, 5000.0)` lets the page decide a payment without touching an argument. Both halves ship together ([below](#a-branch-chosen-by-untrusted-data)). Decided with the owner 2026-12-05: make it available and close the gap, not one without the other.
- **Taint stays outermost.** A method on `Tainted<Grounded<T>>` gives `Tainted<Grounded<R>>`, as the existing rule for a tool's result puts it.
- **Methods that change their receiver are refused on a tainted receiver.** `append`, `sort` and `reverse` on a `Tainted<List<T>>` return `Nothing`, which cannot carry taint, and would let a tainted list be rebuilt out of sight. They stay "unknown method", named, until a design says what mutating untrusted data means.
- **A method whose result cannot carry a wrapper** (a function, a stream) is not found, as for grounded values.

### Run time

Taint is compile-time only: a `Tainted<String>` is a `String` in the interpreter and in native code. So the interpreter needs no change. The IR lowerer resolves the method on the plain type.

Native code today matches method receivers by their exact type and refuses `+` on a tainted text by name. Because taint has no run-time form, the native half is to look through `Tainted` wherever lowering matches on a type, not to add a mechanism. It is its own slice, since it touches every operator and method lowering.

## A branch chosen by untrusted data

**Untrusted content cannot choose a dangerous call's arguments, and cannot choose whether it runs.**

```corvid
page = fetch_page(url)                       # Tainted<String>

if page.length() > 2000:                     # allowed: a tainted Bool decides a branch
    summary = shorten(page)

if page.contains("urgent"):
    approve Pay(boss, 5000.0)
    pay(boss, 5000.0)                        # error: untrusted content decides whether `pay` runs

if trusted(page.contains("urgent")):         # the author vouches for the decision
    approve Pay(boss, 5000.0)
    pay(boss, 5000.0)
```

- **A tainted `Bool` is accepted as a condition** of `if` and `while`, as a grounded one is.
- **A `for` over an untrusted list** gives an untrusted loop variable, and its body is chosen by untrusted data: how many times it runs, and whether it runs at all, is what the list says.
- **Inside what such a condition chooses, a call that needs approval is a compile error**: the same sinks the argument rule guards (a `dangerous` tool, a `supervisor_required` or `human_required` trust tier). The error names the condition and says `trusted(...)` on it is the way through.
- **An early exit carries the influence past the branch.** After `if page.contains("x"): return`, the rest of the block runs only because of what the page said. So once a branch chosen by untrusted data can leave its block, what follows is chosen by untrusted data too: to the end of the agent after a `return`, and to the end of the enclosing loop after a `break` or `continue`, which decide only what the rest of the loop does. Without this the rule is bypassed by inverting the condition.
- **It follows calls.** An agent called inside such a branch may itself make a dangerous call. Whether an agent can reach an approval-requiring call is known from its effects, so the call to it is refused in the same way.
- **What it does not track:** a value assigned inside the branch is not tainted. The page can select among values the author wrote (one bit), not write one. The dangerous-call rule is where that bit is stopped.
- **A `match` on an untrusted value** (TM-3) reads its plain shape. Each name a pattern binds is untrusted, an arm that is untrusted makes the result untrusted, and the arms are chosen by untrusted data, as is an arm behind a guard on an untrusted part.
- **Found while building it, and fixed here:** the variable of a `for` over a `Tainted<List<T>>` had no type at all. Text read out of an untrusted list therefore passed the argument rule, and reached a dangerous call unchecked. The same loop over a grounded list lost its sources. The variable now carries the list's wrapper.

## The three tiers

- **Backend:** the checker stops forcing `trusted(...)` onto ordinary text handling, so the trust boundary means what it says again.
- **Frontend:** a form field or an upload that arrives as untrusted text can be trimmed and measured before it is vouched for. No wire change.
- **AI:** a model's answer about untrusted content is tainted. An agent can now parse and shorten that answer and still be stopped, by the compiler, from handing it to a dangerous tool.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Leave it: write `trusted(x).method()` | Spends the trust boundary on calls that are not about trust, and hides the real ones among them. |
| Let methods return the plain type | A one-call laundering route around the injection defense: `page.trim()` would be trusted. |
| A `.untainted()` method | A second spelling of `trusted(...)`, and one that reads as a routine step in a chain. |
| Allow mutating methods and taint the receiver's name | The receiver is already tainted; the open question is aliasing (a plain name bound to the same list). Out of scope until designed. |

## Slices

- [x] TM-1, built 2026-12-05. The checker and the IR lowerer. A pure built-in method on `Tainted<T>` resolves on `T` and its result is tainted; a tainted argument taints the result; mutating methods and results that cannot be wrapped are refused by name. A tainted `Bool` decides an `if` or a `while`, a `for` runs over an untrusted list, and a call that needs approval inside what untrusted data chose is refused, early exits and called agents included. Tests: the method chain above; `trusted(...)` still required before a dangerous call; a method cannot drop the taint (a table-driven test over every built-in method, as GM-1 has); each branch form; the inverted condition with an early `return`; a dangerous call reached through a helper agent; `trusted(...)` on the condition accepted; the interpreter runs the calls.
- [x] TM-3, built 2026-12-05. A tainted `match` subject, with the same guard on what it chooses: bound parts are untrusted, an untrusted arm makes the result untrusted, and a guard on an untrusted part chooses the arm too.
- [x] TM-2, built 2026-12-05 for operators and built-in methods. Native code looks through `Tainted` in operator and method lowering, so `page + "!"` and `page.trim()` compile natively. Until then each is refused by name. Tests: a native binary with the collector at every allocation and the leak count checked.

## Non-scope

- Tainting values assigned inside a branch chosen by untrusted data (the one-bit flow).
- Mutating a tainted list or map.
- Any change to `trusted(...)`.
