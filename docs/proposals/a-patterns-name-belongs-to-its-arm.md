# A pattern's name belongs to its arm

Readiness items 555 and 557, decided on 2026-12-28. This replaces what two earlier proposals say about names a `match` pattern binds: [a local keeps one type across a branch](a-local-keeps-one-type-across-a-branch.md) and [a name has a value before it is read](a-name-has-a-value-before-it-is-read.md).

## The fault

```corvid
agent main() -> Int:
    r: Result<Int, Int> = Ok(4)
    match r:
        Ok(v) -> v
        Err(v) -> v
    return v + 1
```

The checker accepted this. `corvid run --target interp` printed `5`. `corvid run --target native` refused it with "no variable for local `v` — compiler bug" (557). With `v = 100` written before the `match`, the interpreter printed `5`, the pattern's 4 plus 1, and native code read the 100 from before the `match` (555): one program, two answers.

Both come from one cause. A name lived for the whole body, a pattern bound it as `=` does, and so a pattern's name was a name of the body that only one arm had given a value. The checker had grown three rules to make that safe (`E0271` for a pattern rebinding a name with another type, `E0272` for a name the arms gave two types, `E0274` for a later arm reading a name an earlier arm may not have bound), and native code a way to hand a failed guard's value on to later arms. Each was a patch on the idea that an arm's name outlives its arm.

## The decision

**A name a `match` pattern binds belongs to its arm.** The arm's guard and its result read it. It ends with the arm.

```corvid
agent size(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> v * 2
        Ok(v) -> v + 100
        Err(v) -> v.length()

agent next(r: Result<Int, Int>) -> Int:
    v = match r:
        Ok(found) -> found
        Err(code) -> 0 - code
    return v + 1
```

Two refusals follow from it, both made where names are resolved, so `corvid check`, `corvid run` on either engine, `corvid build`, `corvid serve`, the REPL and the playground all say the same thing.

**1. A read outside the arm is refused (`E0346`)**: after the `match`, or in another arm.

```text
[E0346] error: `v` is read outside the match arm that binds it: the pattern on line 5 gives `v` a value for its own arm only, so here it holds nothing
  Help: give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`
```

**2. A pattern may not bind a name that already has a value where the `match` is written (`E0347`)**: a name of the body, a parameter, a loop variable, a lambda's parameter, a name an enclosing arm's pattern binds, or the same name twice in one pattern.

```text
[E0347] error: this pattern binds `v`, and `v` already has a value here, given on line 3. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use
  Help: give the pattern another name, and read that name inside the arm: for example `inner_v`
```

## Why this and not the alternatives

**One local, visible after the `match`** (what 557 asked native code to do). Two arms can bind one name at two types, so the name after the `match` has a type only sometimes. A reader of `return v + 1` must read every arm to know whether `v` has a value and which. And a pattern silently overwriting a local from before the `match` is the surprise 555 is. It is also the shape that needed three checker rules and a native mechanism to be safe.

**Shadowing: a pattern may reuse an outer name, and the outer one comes back after the arm.** This is what Rust does, and it reads well there because `let` marks every new name. Corvid has no `let`: `count = 1` binds or binds again. If an arm ever holds statements, `count = count + 1` inside an arm whose pattern bound `count` could not say which `count` it writes. Refusing costs one rename today and can be widened to shadowing later without breaking any program; shadowing could not be narrowed later.

**Keep a later arm's read of a failed guard's name** (shipped unreleased on 2026-12-26 as `E0274` and its allowed cases). It let `Ok(_) -> v + 100` read the `v` of `Ok(v) if v > 10`. The later arm can bind the value itself, `Ok(v) -> v + 100`, in fewer words and with nothing to work out; the rule that decided when the read was safe was a pattern-coverage proof a reader had to redo in their head.

The form chosen is the smallest: no new syntax, one sentence to learn, and the common case (`Ok(v) -> ...`, `Err(e) -> ...`) is unchanged.

## The edges

| Case | Ruling |
| --- | --- |
| Nested patterns: `Some(Ok(v))`, `whole @ Box(w, h)`, `Claim { urgent: true, amount }` | Every name the pattern binds, at any depth, belongs to the arm. |
| The same name in two arms, of one type or two | Allowed. Each arm's name is its own local; neither sees the other's. |
| A guard | Reads its own arm's names. A failed guard ends them. |
| A later arm reading an earlier arm's name | Refused, `E0346`. The later arm binds the value in its own pattern. |
| A `match` in a loop | Allowed; each pass binds the arm's names anew. A pattern that takes the loop variable's name is refused, `E0347`. |
| A `match` inside another arm | Allowed. The inner pattern may not take a name the outer arm's pattern bound (`E0347`). |
| A lambda in an arm reading the arm's name | Allowed: the lambda captures it by value when it is made, as it captures any name. Native code does not run a function written in an arm yet, and refuses it by name as before. |
| A `match` inside a lambda | Its patterns may not take the lambda's parameter or a name of the body around it (`E0347`). A name an arm inside the lambda bound, read outside the lambda, is an undefined name (`E0301`): the lambda's whole scope has ended. |
| One name twice in one pattern, `Both(n, n)` | Refused, `E0347`. Before, it was accepted and the second silently won (the program printed the second part). |
| `_` | Binds nothing; unchanged. |
| A capitalized name | Tests for a variant and never binds (`E0328`); unchanged. |
| A pattern name equal to an agent, tool, calc or type name | Kept as it was: the pattern binds it, and inside the arm it is the pattern's value. It now ends with the arm, so after the `match` the name is the declaration again; before, it stayed the pattern's value for the rest of the body. |
| The body binding the name after the `match` (`v = 3` below it) | Allowed: that is a name of the body, new at that line. |
| A later `match` binding the same name | Allowed: each arm's own. |
| `if`, `else`, `for`, `while` | Unchanged. A name both sides of an `if ... else` bind is a name of the body and is read after it; `E0271`, `E0273` and `E0275` hold as before. The reference says so beside the rule, since it is the contrast a reader asks about. |
| A destructuring statement, `Order { id, total } = order` | Unchanged, and not an arm: it is an assignment, binds names of the body, and may bind a name the body already has, as `id = ...` may. |
| `try ... else failure -> ...`, a `replay` arm's capture, a `parallel for` item, a lambda's parameter | Unchanged. Each already had a scope of its own. They shadow an outer name without a word, where a pattern is now refused; that difference is reported for the list (see the dev-log entry). |

## Where it lives

`crates/corvid-resolve/src/resolver/arm_names.rs`, beside the scope stack it uses. Each arm is one scope: opened before its pattern, closed after its result. A pattern's name is always a fresh local. The resolver keeps the names of arms that have ended only to word the error when one is read too late.

Nothing derives scopes a second time. The checker reads the resolver's locals, and because no local is shared between arms or between an arm and the body, its match-specific rules had nothing left to refuse and are removed: the `match` half of `checker/branch_bindings.rs`, the "may have no value in this arm" walk in `checker/match_coverage.rs`, and `E0272` and `E0274`, which join the retired codes (a code is never reused). `E0271` no longer names a match arm.

## Both engines

The interpreter bound a pattern's names into the body's one environment and left them there. A later lambda captured them, and the values stayed alive to the end of the body. It now ends an arm's names when the arm is done or its guard fails.

Native code declares a variable for each local where it is bound. With every arm's names locals of its own, nothing crosses from one arm to another or out of the `match`, which is the case native code always ran. What it built on 2026-12-26 to hand a failed guard's value to later arms (`lowering/expr/match_value.rs`) has no program left that uses it; removing it is the native session's, and is reported to it.

One test, `crates/corvid-cli/tests/a_patterns_name_belongs_to_its_arm_on_both_engines.rs`, shows both refusals with the same words from `corvid check`, `--target interp` and `--target native`, and runs one program of arm-owned names (one name at two types, beside a guard, in a loop, in a nested `match`, in a lambda that captures) on both engines and compares the answers.

## The three tiers

One resolver serves an agent's body, an action, a route and a page's view code, so the rule is the same in each and is declared once. Nothing here is specific to the interface or to an assistant. What an assistant or a coding tool gains is indirect: the compiler's answer to "what can this line read?" no longer depends on which arm ran.

## Stability

[What may change](../stability.md) applies its "New refusals" rule: the compiler starts refusing something that was a mistake all along, listed in the release notes, not a change of meaning to a correct program. That holds for the two faults:

- a pattern's name read after the `match` where the body never bound it: no built program ever did this (native code refused it as a compiler bug);
- a pattern taking a name bound before the `match`, read after: the two engines gave two answers.

It does not hold for every program now refused. These ran the same on both engines and are refused now:

- a pattern that takes a name already in use, where the name is not read after the `match` (or is, with the engines happening to agree);
- one name twice in one pattern;
- a later arm reading a guarded earlier arm's name. Native code has run this only since 2026-12-26, unreleased; on the interpreter it ran in released versions.

Each is fixed by renaming one name, or binding it in the arm that reads it, and the error says which. The count of such programs in this repository is in the release record, [a pattern's name belongs to its arm](../releases/next-a-patterns-name-belongs-to-its-arm.md).

## Out of scope

- Statements inside an arm. An arm is an expression today.
- Shadowing. The refusal can be widened to it later.
- Removing native code's hand-on of a failed guard's value: the native session's.
