# User-defined generics

Proposal only. Keep user-defined generics after version 1, including generic calculations and records. An apparently small change to a helper reaches every type consumer, from a form's input schema to native ownership. The first useful release should support both records and calculations together. Keep the existing built-in types and [the book's planned examples](../book/05-types.md) unchanged until the execution paths agree.

## One choice, many types

A reading club compares two possible books. The same calculation could choose between two dates or two prices.

```corvid-planned
type Pair<T>:
    left: T
    right: T

calc choose<T>(values: Pair<T>, take_left: Bool) -> T:
    if take_left:
        return values.left
    return values.right

agent main() -> String:
    titles = Pair("Dracula", "Emma")
    return choose(titles, false)
```

The expected result is `Emma`. A pair of integers should work too. A pair with a title on one side and a price on the other should point at the price and say “Both sides of this pair need the same type. The left side is text. Write text on the right too, or use a record with two different fields.”

## Type variables in the checker

Give each declaration its own ordered list of type parameters. Identify a parameter by its defining declaration and position. Resolve it in type positions only. Reject duplicate parameters, wrong argument counts, unbound names and attempts to shadow a built-in type. In the [checked type representation](../../crates/corvid-types/src/types.rs), distinguish a declared parameter, a fresh inference variable and an error. Reusing the error type for a parameter would hide mistakes.

Check a generic body once with its parameters held abstract. A calculation may return a value of type `T`, store it in a pair, or pass it to another function accepting that same type. It cannot assume that every `T` has a length, a public JSON form or an addition operation. Reject such a body at its definition, even when every caller happens to pass text.

At each use, create fresh variables, match arguments and any expected result against the signature, and solve repeated occurrences consistently. Expand transparent aliases in their defining module. Preserve the identity of imported records even if their names match. Reject a solution containing itself. Treat mutable containers as invariant. If an empty list leaves a variable unresolved, show how to give the binding a concrete type. Start with inference at call sites and explicit arguments in type positions. Leave explicit call arguments, bounds, traits and higher-rank types for later.

## Monomorphization before every backend

Produce a concrete copy of each required calculation or record in one shared pass before execution or code generation. Start from entry points, exported concrete wrappers, routes, actions, jobs, tests and browser handlers. Include any types needed by public schemas even when no ordinary call constructs them.

1. Key each instance by the declaration's stable module identity and its ordered, resolved type arguments. Use a canonical encoding for cache keys and generated names. Include the definition and dependency versions in build invalidation. An alias of `Int` shares its instance with `Int`. Different records called `Book` do not.
2. Reserve a concrete identity before visiting the body. Substitute recursively in fields, variants, locals, closures, pattern bindings and signatures. Use the [IR type visitor](../../crates/corvid-ir/src/type_visit.rs) for type slots, then redirect constructors and calls to concrete identities. Enqueue newly reached instances. Repeated calls share a copy.
3. Allow ordinary recursion back to the same instance. Refuse recursion that continually nests arguments, such as a call from `f<T>` to `f<List<T>>`. Diagnose infinitely sized record layouts separately. Bound compiler work and report the instantiation chain on exhaustion. Never fall back to erasing a type.
4. Verify that every executable type is concrete. Preserve definition and call spans for errors. Generate contracts, cost summaries, trace metadata and code from this same checked set. Keep template definitions available to downstream source modules.

| Consumer | How it uses the result |
| --- | --- |
| Interpreter, tests and replay | Dispatch ordinary concrete calls. Keep the same value and source representations as hand-written concrete code. |
| Native executables, servers and job runners | Give Cranelift concrete signatures, layout and ownership information before lowering. Declare symbols before defining recursive bodies. |
| Static and dynamic libraries, bindings and generated clients | Export only concrete signatures with stable public names. Require an explicit concrete wrapper for an open generic export. Never expose a compiler-generated symbol as a public API. |
| WebAssembly and browser handlers | Lower the same instances within the target's supported types and effects. Refuse unsupported instances by source name. A web bundle's source-backed routes use the same specialization rules. |

For native code, `Pair<Int>` and `Pair<String>` may need different field operations even on a machine where their slots have identical sizes. Select type descriptors, copying, destruction and tracing from the substituted types. Run ownership analysis after substitution. Returning one side must keep that value alive when the pair is dropped. Test both branches with shared text and nested lists, including failure paths. No runtime type dictionary or interpreter is required in a native executable.

## Effects, sources and permission

* **Effects and budgets.** Keep calculations pure. Generic agents, effect parameters and effectful callback polymorphism are outside the first release. A concrete caller still pays for every effect it reaches. Sharing generated code never merges charges, approval requests or trace events.
* **Grounding.** Choosing between two `Grounded<String>` values returns the selected value with its own sources. Do not combine both source lists merely because both arguments were passed. Never infer plain text in order to accept a mixture of grounded and ungrounded values. Keep taint, secrecy and the existing rules for control dependencies intact.
* **Refinements.** Apply existing field and parameter checks after substitution at construction, decoding and assignment. A numeric range on an unconstrained `T` is invalid. The same machine layout does not authorize removal of a field's bounds or refusal message. Refuse any representation that cannot enforce the rule.
* **Approvals.** Keep the tool's identity, argument values, caller and lexical scope in the existing approval check. Pairing arguments cannot authorize a tool. Calling the same instance twice must never reuse a previous approval. Do not allow a generic wrapper to serialize a protected caller or expose an unapproved action to an assistant.

## Alternatives and delivery

Erasure would shift layout, validation and ownership decisions into each backend. Generating concrete copies separately in each backend would duplicate reachability and risk different public schemas. Shared monomorphization costs build time and binary size. Measure both with many repeated and distinct types before expanding scope.

After grammar review, first implement declaration checking and inference behind an explicit refusal until executable. Next deliver the shared pass and paired interpreter and native tests together. Compare the example, nested records, repeated uses, cross-module aliases, source lists, failed refinements and denied calls. Check that mixed arguments, unbounded specialization and unsafe exports fail before execution. Then verify WebAssembly, web bundles and library contracts, including named capability refusals. Publish examples only for proven paths. Keep existing accepted syntax and concrete ABI names under [the stability policy](../stability.md).
