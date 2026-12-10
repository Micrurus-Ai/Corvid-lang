# Calcs evaluated at compile time

The rest of Phase 3 of [pure functions as a headline feature](pure-functions-as-a-headline.md). Status: decided, to build. The first slice, constant `Int` arithmetic (`E0268`), is built.

## The problem

A `calc` only computes. So when it is called with constants, the compiler could know the answer, and today it does not look:

```corvid
calc make_sku(n: Int) -> String:
    return "SKU-" + n.to_string()

type Order:
    sku: String where len_between(10, 10)

agent seed() -> Order:
    return Order(make_sku(5))        # "SKU-5" is 5 characters: fails when run
```

```corvid
calc share(total: Int, people: Int) -> Int:
    return total / people

agent demo() -> Int:
    return share(100, 0)              # division by zero: fails when run
```

Both failures are certain from the source. Both are found when the line runs, which for a branch taken rarely may be in production.

## The design

**The compiler runs the calc.** An expression made only of constants and calls to calcs is evaluated during compilation, by the interpreter that would run it. If it cannot succeed, that is a compile error at the expression, saying what it does:

```text
[E0269] `share(100, 0)` can never succeed: division by zero
   in `share`, line 2: return total / people

[E0269] `Order(make_sku(5))` can never succeed: `Order.sku` must be len_between(10, 10), and `make_sku(5)` gives "SKU-5"
```

Nothing is written for this. There is no keyword, annotation or `const` form: calling a calc with constants is enough.

### What counts as constant

An expression is constant when everything in it is written in the program:

- a literal: a number, text, `true`, `false`;
- arithmetic, comparison and logic on constants;
- a call to a `calc` whose arguments are constant;
- a record or a variant built from constants.

A name, a parameter, a call to an agent, a tool or a prompt, and anything that touches the world are not constant, and the expression holding them is evaluated when run, as now. Following a name bound once to a constant (`limit = 50`) is a later slice.

The compiler evaluates each largest constant expression that contains a calc call. (Constant arithmetic without a call is the first slice's `E0268`, which stays.)

### What is done with the result

In this slice the result is used to **find certain failures**: an arithmetic fault, a broken refinement on a record or an argument, a `match` or index that cannot succeed, an explicit failure. The value is not written into the program in place of the call. A calc is pure, so doing that would change nothing a person can observe except speed; it is a separate slice, taken when there is a measurement that asks for it.

### The step limit

A calc can loop. The compiler never hangs on one:

- Each evaluation has a budget of **1,000,000 steps** (one step per expression evaluated), and one compilation a total of **20,000,000**.
- An evaluation that runs out is stopped and left for run time. The compiler says so once per expression, as a note, not an error: "`fib(40)` was not evaluated while compiling: it needs more than 1,000,000 steps; it is evaluated when run."
- Steps are counted, not timed, so the same source gives the same diagnostics on every machine.

The limits are fixed in this slice. A setting to change them waits for a program that needs it.

## Why this design

- **One evaluator.** The compiler runs the interpreter, the same code that runs the program, with the same checked arithmetic, the same refinement rule and the same builtin methods. A second, smaller evaluator inside the checker would be a second copy of every operator and method, and the two would drift. This is the repository's single-source rule applied to evaluation.
- **Nothing to learn.** No `const fn`, no `comptime`. The property that makes it safe, purity, is already declared by writing `calc`.
- **Safe by construction.** A calc may call only other calcs and pure builtins; a tool, a prompt, an agent, an `approve`, `ask` or `replay` inside one is already a compile error (`fn_check.rs`). So running one while compiling cannot spend money, call a model or wait for a person. The first slice audits the builtin table for anything that reads the clock, the environment or a file, and refuses evaluation of a calc that reaches one, so a result can never differ between compiling and running.

Considered and not chosen:

- **An evaluator in the type checker.** Earlier in the pipeline, so the editor would show results as you type with no lowering step; but it is the second copy described above.
- **A `const` or `comptime` keyword** to ask for evaluation. It moves the work to the author and leaves the unmarked failures unfound.
- **Time limits.** Simpler to explain and different on every machine.
- **Failing the build when the limit is hit.** It would make a slow but correct calc a compile error.

## Composition with the guarantees

- **Effects, approval, budgets.** A calc has none, which is what lets it run here. Evaluation uses a runtime with no tools, models or stores attached, so a bug in the purity check could not reach the world either: the call would fail by name.
- **Replay.** Nothing is recorded and nothing is replaced, so traces are unchanged.
- **Provenance.** A constant has no source to lose; no value is substituted.
- **Determinism.** Step counts and results do not depend on the machine.

## How it is built

1. **A step limit in the interpreter.** An optional budget on an interpreter, counted where expressions are evaluated; running out is its own error kind. With no budget set, nothing changes for a run.
2. **The pass**, in the driver, after a file lowers with no errors: walk each agent's and calc's body, find the largest constant expressions that contain a calc call, and evaluate each on a helper thread, since the interpreter is asynchronous and the compile pipeline is not. A failure becomes `E0269` at the expression; a spent budget becomes the note.
3. **Where it runs.** Every command that compiles through the driver: `check`, `run`, `build`, `test`, `serve`, and the editor's live checking.

**Narrowed for now, by name.** The browser playground checks with the checker alone and does not run the interpreter while checking, so it does not show `E0269` yet. The reference says so; widening it is a roadmap item with the playground's other gaps.

## Three tiers

- **Backend.** A route that builds a record from constants through a calc is checked before it is deployed.
- **Frontend.** A page's fixed values (a default page size, a placeholder record) are checked the same way.
- **AI.** Phase 2 makes a calc a field's refinement, shared by every tier. A tool description or an example built from constants through that calc is then known good at compile time, so an assistant is never shown an example the server would refuse.

## Tests

- Each kind of certain failure through a calc: arithmetic, a refinement on a record field and on a parameter, through nested calc calls, with the calc's own line named.
- A constant calc call that succeeds compiles; one with a run-time argument is left for run time.
- A calc that exceeds the step limit gives the note, compiles, and still runs.
- A calc that loops forever does not hang the compiler.
- The total budget: many expensive calls stop being evaluated after the total, with one note.
- The same program gives the same diagnostics run twice.
- No evaluation reaches a tool or a model: a test with a runtime that fails on any call.
