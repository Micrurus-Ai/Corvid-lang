# A called function value counts toward its caller's limits

Readiness item 443, found with 439 (#1337).

## The problem

The effect analysis reads a call of a function value as doing nothing. A lambda's calls count toward the agent where the lambda is written, so a lambda written in an agent with no limits, passed to a limited agent that calls it, runs its calls where nothing checks them:

```corvid
effect transfer_money:
    cost: $0.50
    trust: human_required

tool move_money(id: String) -> Int dangerous uses transfer_money

@trust(autonomous)
@budget($0.10)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent main() -> Int:
    approve MoveMoney("acct")
    return guarded(fn (id) -> move_money(id), "acct")
```

This compiled. `guarded` promises it runs on its own and spends at most ten cents, and it moves money that needs a person, at fifty cents a call. `@trust`, `@budget`, the count of approval steps, `E0747` (a served action that asks a terminal) and `uses` could all be walked past this way. So could `calc`, which is checked pure: `calc twice(f: (String) -> Int, ...)` called with the same lambda moved money twice.

A guarantee that can be walked past is not a guarantee, so this is closed, not narrowed by convention.

## The decision

**A function type the source writes, `(Int) -> Int`, takes only a function that computes its result.** A lambda that calls a tool, a prompt or an agent (by name, as a method, or through an import), asks a person, or reads or writes the database *has effects*, and cannot be passed, kept or returned through a written function type: as an argument to an agent or a `calc`, as a record's field, as a value returned, or through a parameter whose type is not known. The program above is refused when checked, with error `E0748`:

```text
[E0748] error: a function that does things cannot go here: `(String) -> Int` takes only a function that computes its result, and this lambda contains a call to tool `move_money`
help: make the call where the function would be passed and pass its result, or make it in the agent that receives the function, where its effects count toward that agent's limits. A lambda given to a built-in method such as `map` or `filter` may make calls, since they count where the lambda is written. A function type cannot yet say what its value may do
```

**What stays exactly as it is:**

```corvid
agent main(ids: List<String>) -> List<String>:
    doubled = [1, 2, 3].map(x -> x * 2)        # pure: goes anywhere
    summaries = ids.map(id -> describe(id))    # has effects: fine, map calls it here
    return summaries
```

- A pure lambda goes anywhere, unchanged: `list.map(x -> x * 2)`, a `calc` passed by name, a lambda passed to an agent or kept in a record.
- A lambda with effects given to a **built-in method** (`map`, `filter`, `fold`, a table's `where`, `rerank`) is allowed: the method calls it right where the call is written, inside the agent that wrote the lambda, so its effects already count toward that agent's `@trust` and `@budget` (a `@budget` agent that maps a costly prompt over a list is refused as unbounded, as before).
- A lambda with effects called in the body that wrote it is allowed, for the same reason.

The rule is held by the type, so it follows the value wherever the value goes: a lambda kept in a local first, put in a list, wrapped in an `Option`, or called by another lambda (which then has effects too). A slot whose type is not known (a lambda parameter written without a type, a call of a value whose type is not known) does not take one, since from there it could reach a written function type.

## How it is built

- `Type::Function` carries `has_effects`. A written function type, a `calc` as a value and an imported `calc` have none; a built-in method's function parameter admits them. A value with effects fits only a type that admits them, and never a slot of unknown type (`types.rs`).
- Whether a lambda has effects is decided by the same walk that decides a `calc` is pure (`checker/fn_check.rs`, now `purity_findings_expr`), so "does nothing outside itself" has one meaning for both. A lambda that calls a function value with effects has them too (`check_function_value_call` records it).
- The walk now also sees a tool, prompt or agent declared in an `extend` block and called as a method, through the checker's `method_calls` record from #1337, the one resolution of a method; there is no second resolver. That also closes a `calc` calling `account.settle()`, which was not refused before.
- A lambda written where a written function type takes it is refused at the lambda, naming its first call. Elsewhere, a mismatch whose only difference is a function value's effects says so in the same words, never as "expected `(Int) -> Int`, got `(Int) -> Int`" (`checker/function_effects.rs`).

## Alternatives

Each in the program above.

1. **Function types that say their effects** (`f: (String) -> Int uses transfer_money`), inferred at the lambda and checked at the parameter, so the receiving agent's `@trust` and `@budget` see what its parameter may do. This is the full design, and the decision here is its first slice: the form with no `uses` already means "no effects", which is what every written function type in the repository wants (all of them take pure lambdas). Writing `uses` on a function type is new grammar shared with the interface side, so under `AGENTS.md` it is proposed first and waits a working day; it is scheduled, not built here.
2. **Check at the call site, with no new syntax**: add each passed lambda's effects to the receiving agent at every call, a whole-program analysis. Sound only if every way a function value travels is tracked (a local, a list, an `Option`, a record field, a value returned, a lambda that hands it on), and the receiving agent's cost would become a different number at every call site. It is a second flow analysis beside the type checker's, the kind of duplicate `AGENTS.md` asks us not to write, and it would still need the type rule for records and returns.
3. **Refuse calling a function value inside a limited agent.** Simple, but refuses the common, safe case (a `@budget` agent that takes a pure comparator), and is not enough: a limited agent that hands its parameter on to an unlimited agent that calls it is still bypassed.

The chosen rule keeps the common case shortest (no new syntax, and every pure lambda unchanged), is sound because the type carries it everywhere a value goes, and is the first step of option 1, not a different road.

## The three tiers

- **Backend:** an agent's `@trust`, `@budget` and approval count hold for everything it can run, including what it is handed.
- **Interface:** a `calc` a page draws with stays pure: a render function such as `std:ui`'s `recover_view(result, render_error)` cannot be handed a lambda that calls a model.
- **AI:** an assistant reaches the application only through declared actions; the limits written on those actions and the agents they call now also bind any function value passed into them, so a caller cannot hand an autonomous agent a step it may not take.

## Stability

`docs/stability.md`, "New refusals": a program that passed a lambda that calls a tool, prompt or agent to an agent or `calc`, kept one in a record, or returned one is now refused. It was the bypass itself: its limits did not hold. Release note `docs/releases/next-a-called-function-value-counts-toward-its-callers-limits.md`. No `.cor` program in the repository does this.

## Native code

The refusal is in the checker, before code generation: `corvid check`, `corvid run`, `corvid serve` and `corvid build` refuse it alike. No run-time path changes.

## Slices

- [x] A written function type takes only a function with no effects; the refusal `E0748`; a method call counts as a call with effects, for a lambda and a `calc` (this pull request).
- [ ] A function type may say what its value may do, `(String) -> Int uses transfer_money`, and the receiving agent's limits count it at each call of the value (grammar proposal first).

## Refined: a function value goes wherever nothing is bypassed

Readiness item 459. The first slice was stricter than soundness needs, and three programs showed it. Each is now allowed, and each bypass above is still refused.

**1. An agent that does nothing is not an effect.** `agent count(id: String) -> Int: return id.length() + 1` only computes, so a lambda that calls it, `fn (id) -> count(id)`, does nothing outside itself and goes anywhere, a `calc` included. "Does nothing" is decided by the same walk that decides a lambda or a `calc` is pure, run over each agent's body and, through it, every agent it calls. Two choices, and why:

- *Not the effect analysis's effect names.* A tool or a prompt declared with no `uses` adds no effect name, yet it acts and costs: a lambda that calls `agent ask_model(id) -> Int: return shout(id)`, where `shout` is a prompt with no `uses`, would have passed as pure into a `@budget` agent. The walk counts the prompt call itself.
- *Checked twice only when needed.* A method call's target (`account.settle()`) is known only after the body that makes it is checked, so which agents do nothing is known only after the whole file is. When the first check refuses a function value, the file is checked once more knowing them, and that answer stands; a program with no such refusal is checked once, as before. The answer does not depend on the order agents are declared in.

**2. An agent with no limits takes a function that does things.** `agent apply(f: (String) -> Int, id: String) -> Int: return f(id)` promises nothing about what it runs, and the lambda's calls count toward the agent that wrote it, as a lambda given to `map` does. So it may be given `fn (id) -> move_money(id)`. An agent is *limited*, and keeps the first slice's rule, when it carries an effect constraint (`@trust`, `@budget`, any dimension), an attribute about how it runs (`@replayable`, `@deterministic`, `@retry`; `@wrapping` is about arithmetic and does not count), a `uses` row, or when something outside the file runs it: an action, a scheduled agent, an exported or `extern "c"` agent. A `calc` stays pure: it never takes one.

The parameter keeps the effects in its type, `f` inside `apply`, so `apply` cannot hand it on to a limited agent, directly, through another unlimited agent, or wrapped in a lambda of its own (`guarded(fn (x) -> f(x), id)`). A program that did this with a pure lambda, which passed under the first slice, is now refused at the line that hands `f` on, since `apply` no longer promises its parameter is pure.

**3. A typed local holds a lambda with effects in the body that wrote it.** `drain: (String) -> Int = fn (id) -> move_money(id)` and then `drain("acct")` was refused, though the same lambda with no written type was not. The local is in the writer's body, where its calls count. When it holds a function that does things, its type says so from that line on, so `guarded(drain, "acct")` is still refused; a pure lambda in a typed local goes anywhere, as before.

**4. A bound lambda takes its parameter types from its calls.** `double = fn (n) -> n * 2` then `double(2)` gave `n` no type, so a built program met `parameter n: <unknown>`. The checker now reads the calls of `double` that follow in the same block: when every call gives a parameter the same type, from a literal or a local already bound, that is its type, and the lambda is checked with it (`label = fn (n) -> n + "!"` then `label(2)` is now a compile error, not a failure at run time). Calls that disagree, or give a type that is known only once they are checked (`size(make_name())`), leave it unknown, as before; requiring an annotation there would refuse programs that run today. Native code lowering these lambdas is the native side's work, now given known types where the calls fix them.

**A hole the first slice left, closed here.** A lambda that *handed on* a function value with effects, without calling it, was read as pure: `guarded(fn (id) -> [id].map(drain)[0], "acct")` passed `drain` to `map` inside the lambda, and `guarded` ran it. A lambda that uses a function value with effects in any way, to call it, give it to an agent or a built-in method, or return it, now has them.

### Why it stays sound

Every place a lambda's calls can run unseen still takes only a function that computes:

```corvid
@trust(autonomous)
@budget($0.10)
agent guarded(f: (String) -> Int, id: String) -> Int:
    return f(id)

agent apply(f: (String) -> Int, id: String) -> Int:
    return guarded(f, id)                            # refused: E0748, `f` may do things

agent main() -> Int:
    approve MoveMoney("acct")
    a = guarded(fn (id) -> move_money(id), "acct")   # refused: E0748, as before
    return apply(fn (id) -> move_money(id), "acct")  # allowed: counts toward `main`
```

- Written outside limits and passed into a limited agent: refused, unchanged (`a_lambda_that_drains_an_account_cannot_be_passed_to_an_autonomous_agent`, `a_lambda_that_calls_a_costly_prompt_cannot_be_passed_to_a_budgeted_agent`).
- Passed through an unlimited agent into a limited one: refused where it is handed on, directly or through a chain (`an_agent_with_no_limits_cannot_hand_its_function_on_to_one_with_limits`).
- A lambda's calls still count toward the agent that wrote it: its `@trust` sees their effects, and a `@budget` writer is refused as unbounded for a costly lambda however often the receiver calls it (the cost analysis already treats a lambda with a costly body as called an unknown number of times).
- "Does nothing" follows calls through agents, and counts a tool or prompt with no `uses` (`an_agent_that_does_something_through_another_still_counts`).

### Slices

- [x] An agent that does nothing is not an effect; an agent with no limits takes a function that does things; a typed local holds one in the body that wrote it; a bound lambda's parameter types come from its calls; handing on a function value with effects counts (item 459).
