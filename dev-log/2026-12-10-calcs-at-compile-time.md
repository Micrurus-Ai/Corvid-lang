### A constant expression that calls a calc is evaluated while compiling (calc Phase 3, slice 2)

**Why.** A `calc` only computes, so `share(100, 0)` and `Order(make_sku(5))` have one outcome, and it was found only when the line ran. The [proposal](../docs/proposals/calcs-at-compile-time.md) has the compiler run them.

**What changed.**

- **The pass** (`pipeline/constant_calls.rs`), run at the end of lowering on a file with nothing else wrong. It finds each largest expression made only of constants that calls a calc, and evaluates it on the interpreter with the step budget from the previous slice.
- **`E0269`**: an expression that fails every time it runs. The message quotes the expression and the failure, and the hint gives the line inside the calc where it stops: "`share(100, 0)` can never succeed: division by zero", "it stops at line 10: `return total / people`".
- **`W0213`**: an expression that needs more than 1,000,000 steps, or nests calls more than 200 deep, is left for run time and said so. A file's evaluations share 20,000,000 steps; when they are spent, the rest are left with one note. `corvid check` shows these with its warnings.
- **Constant** means: literals; operators, field access, indexing, lists, `Ok`/`Err`/`Some`/`None`, records and variants over constants; builtin methods; and calls to calcs. Names are not followed. Seven builtins are never evaluated here: the one that reads who is calling, the two built to be slow (password and secret checks), and the four that render forms.
- **Certain failure** means: an arithmetic fault, a broken refinement on a field or a parameter, an index out of range. Any other error from the evaluation is read as "not known here" and left for run time silently, so the pass cannot refuse a program for a reason that is the pass's own.

**Design.** The pass sits in the driver, after lowering, because that is where the interpreter can be called; the checker is below it. Every command that compiles through the driver gets it, including the editor's live checking. The builtin table was audited as the proposal asked: no builtin method reads the clock, the environment or a file.

**Narrowed, by name.** The browser playground checks without lowering, so it does not show `E0269` or `W0213`. A calc in an imported module is evaluated when called from the file being compiled, but constant expressions written inside the module are reported when that module's own file is compiled.

**Three tiers.** A route's, a page's and an agent's fixed values built through a calc are all checked by the one pass.

**Tested.** Each kind of certain failure, including through nested calcs and inside a larger constant expression (reported once, for the whole expression); constant calls that succeed, and calls with a run-time value or a name, compile; a long loop, an endless loop and a million-deep recursion each compile with one note and do not hang or crash the compiler; the same file gives the same diagnostics each time; and what the compiler refuses fails the same way when run with a run-time value. `corvid check` was run over the repository's example programs with the pass on.
