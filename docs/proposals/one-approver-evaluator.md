# One evaluator for approvers loaded from source

Written 2026-12-03 by the Mac session, for the roadmap item "Approvers loaded from source run on a second, small evaluator", which Desktop handed over the same day.

## The problem

A host that embeds a Corvid library (a `cdylib`) can load an approval policy from a `.cor` file at run time with `corvid_register_approver_from_source`, and `corvid approver simulate` previews what that policy decides. Both run the policy's `approve_site` agent on `MiniApproverProgram` (`crates/corvid-runtime/src/approver_bridge/simulate.rs`). That is a second evaluator of about 500 lines, separate from the interpreter, and it falls short in four ways:

- **It runs a subset of the language.** It has `let`, `if` and `return`, a few operators, struct construction, field access and list indexing. It has no method calls, no `match`, no loops, no `Decimal`, no `Result`, no string methods and no standard library. A policy that would type-check and run anywhere else is refused at load, or its decision depends on which evaluator ran it.
- **Arguments arrive as JSON text.** `ApprovalArgs.values` is a `List<String>`, so a policy that wants to cap a transfer at 500 parses text. A typed `Decimal` amount never reaches it.
- **Money is a `Float`.** `ApprovalContext.budget_remaining_usd: Float` reintroduces the rounding that exact money XM-1 to XM-3 removed everywhere else.
- **It can drift.** Every language change has to be copied into it, or approvers silently fall behind. This is the "Single source of truth" rule's canonical failure.

The reason for the second evaluator is a dependency cycle. The interpreter (`corvid-vm`) depends on `corvid-runtime`, and the native library links `corvid-runtime` alone, so the runtime cannot call the interpreter.

## The design

**The interpreter decides every approver, and the library that loads approvers links it.**

1. **A hook in the runtime.** `corvid-runtime` declares `trait ApproverEngine { fn load(...); fn decide(...) }` with one process-wide slot for it. The approver bridge keeps what it does today (reading the file, the prelude, type checking, the safety and budget checks, the C structs) and hands evaluation to the engine. When no engine is installed, loading is refused by name ("this library was built without approver loading"), never handled by a smaller evaluator.
2. **`corvid-vm` implements it** over the IR the bridge already lowers, using the same `run_ir_with_runtime` path every `corvid run` uses. That gives one evaluator for programs, approvers and `corvid approver simulate`.
3. **Only libraries that load approvers link the interpreter.** A new staticlib crate, `corvid-embedded-runtime`, is `corvid-runtime` plus `corvid-vm` plus an initializer that installs the engine. A `cdylib` links it. An executable keeps linking `corvid-runtime` alone and does not grow, since it has no approver-loading entry point. The first slice measures the size `corvid-vm` adds to a `cdylib`, without local-model features, and records it in the dev-log.
4. **Typed arguments and exact money, next.** `budget_remaining_usd` becomes `Decimal`, and the arguments arrive as typed values decoded by the routes' public-JSON decoder rather than as JSON text (OA-2, below).

```corvid
# approver.cor: loaded by the host at run time. Today `starts_with`, the
# loop and the money comparison are each refused at load.
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    if site.label.starts_with("transfer"):
        for value in args.values:
            if value.length() > 12:
                return ApprovalDecision(false, "an argument too large to check needs a person")
    return ApprovalDecision(ctx.budget_remaining_usd >= 0.25, "budget check")
```

How typed arguments read in a policy is settled in OA-2. Each approval site has its own argument types, so the choice is between one record per site, generated from the site's declaration, and a typed accessor. OA-2 is written up and agreed before it is built.

## Alternatives considered

- **Compiling the approver to native code at load time (a JIT).** It would be the fastest, but it puts Cranelift and the whole code generator inside every embedding library, which costs more than the interpreter does. Code generation also depends on the runtime, so the same cycle comes back.
- **Moving the interpreter's core into `corvid-runtime`.** That breaks the cycle without a new crate, but it is the largest move in the repository and mixes two responsibilities in one crate, which the file-responsibility rule forbids.
- **Approvers compiled ahead of time into the library.** It has no evaluator at all, but it removes the point of the feature: a host changes its policy without rebuilding the library.
- **Keeping the mini evaluator and growing it.** That is the drift the roadmap item exists to end.

## Across the tiers

- **Backend:** an approval policy is ordinary Corvid with typed arguments and exact money, and it behaves the same under `corvid run`, `corvid approver simulate` and an embedding host.
- **Frontend:** nothing changes on pages. The approval queue already shows decisions and rationales. A typed argument lets a future approval screen show "amount: 500.00" instead of JSON text.
- **AI:** a policy that gates an assistant's actions can read the action's typed inputs (amount, recipient), which is what "the guarantees that make agent access safe" needs. An assistant still cannot see or change the policy.

## Slices

- [ ] OA-1. `ApproverEngine` in the runtime, `corvid-vm`'s implementation, `corvid-embedded-runtime` linked by `cdylib` builds, `corvid approver simulate` on the same engine, the mini evaluator deleted, and the size cost measured. Tests: a policy using `match`, a method call and a loop decides the same in simulate and in a loaded `cdylib`; a library without the engine refuses loading by name; the existing `approval_bridge.rs` and `cdylib_catalog.rs` pass unchanged.
- [ ] OA-2. A `Decimal` `budget_remaining_usd`, with the C API's money given as decimal text next to the existing number, and typed arguments in the form this proposal's OA-2 section settles first. Changing how a policy reads its arguments is a breaking change, so it is written up before it is built.

## Not in scope

- Hot reloading a policy while a decision is in flight. Loading replaces the policy between calls, as today.
- Approvers in WebAssembly builds, which have no approver-loading entry point today.
