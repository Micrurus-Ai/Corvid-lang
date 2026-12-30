# A name has a value before it is read

**Changed on 2026-12-28.** What this page says about a name a `match` pattern binds (read after the `match`, read in a later arm, bound again from before the `match`; `E0272` and `E0274`) was replaced by [a pattern's name belongs to its arm](a-patterns-name-belongs-to-its-arm.md). The rest stands.

Found on 2026-12-26 while building #1394 (a later match arm reading a name an earlier arm's pattern may not have bound). It gives wrong behaviour at run time and a compiler bug in a build, so it goes ahead of the list's order.

## The bug

A name lives for the whole body: `x = 1` inside an `if` binds the same `x` a line after the `if` reads. Nothing checked that a name has a value before it is read, so this passed `corvid check`:

```corvid
agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    return x
```

With `flag` false, `corvid run` stopped at `return x` with "local binding #1 is unbound", a message about the interpreter's own numbering. `corvid build` compiled it, and the binary printed `0` (an empty string for a `String`) with a clean exit: a wrong answer. For a name only some arms of a `match` bind, the build failed instead with "cranelift error: no variable for local `v` — compiler bug". The dev-log entry has the measurements. The same held for

- a name bound in only one side of an `if ... else`;
- a name only some arms of a `match` bind, read after the `match` (`Ok(v) -> 1`, `Err(_) -> 0`, then `return v`);
- a name bound in a `for` or `while` body, or the loop variable, read after the loop, which may have run zero times;
- a name bound in a `while true` loop only on some paths to a `break`;
- a name a record's shorthand field (`Point { x }`) or a compound assignment (`x += 1`) reads.

A read before any binding in straight-line code (`y = x + 1`, then `x = 2`) was already refused: the resolver reports `x` as not declared.

## The rule

**A read of a name the body binds is accepted only where every path that reaches the read gave the name a value.** A path that ends with `return`, `break` or `continue` never reaches the read, so a branch that leaves does not count against it:

```corvid
agent pick(flag: Bool) -> Int:
    if flag:
        x = 7
    else:
        return 0
    return x          # accepted: the only path here bound `x`
```

The refused program reads:

```text
[E0275] error: `x` may have no value here: the `if` above gives it one only when its condition is true
  Help: give `x` a value before the `if`, such as `x = ...` with the value it should have otherwise, so every path to this line gives it one
```

The error points at the read, names the variable, and says which path leaves it without a value: the `if` with no `else`, the `else` (or the `if` branch) that does not bind it, the arm of a `match` that does not, the loop that may run zero times, or the `break` that leaves a `while true` loop first.

### What each construct does

| Where paths part | Each path starts from | After it, a name has a value when |
| --- | --- | --- |
| `if` with no `else` | the state before the `if` | the `if` branch binds it, or that branch ends with `return`, `break` or `continue` |
| `if ... else` | the state before the `if` | both sides bind it, or the side that does not ends early |
| `match` (and `a if c else b`, which the parser writes as one) | the state after the scrutinee | every arm binds it |
| `for`, `while` | the state before the loop | it held a value before the loop: the body may run zero times |
| `while true` | the state before the loop | it has one at every `break` (with no `break`, nothing after the loop runs) |
| `try ... else` | the state before the body | both the body and the fallback give it one: the body may fail part way |
| `a and b`, `a or b` | the state after `a` | `a` gives it one: `b` may not run |
| a lambda's body, a `parallel for` body, a `replay` arm | the state where it is written | it held a value there: these run later, more than once, or not at all |

A loop body is checked once, from the state before the loop. That is its first pass, the one with the fewest names bound, so a read in the body that the first pass would find empty is refused, and later passes only add names.

**Match guards.** A guard that fails sends the value to the next arm after the pattern bound its names, so a later arm reading a name only an earlier arm's pattern binds can find it holding a value (`Ok(v) if v > 10 -> 1`, then `Ok(_) -> v`). Whether it does is the pattern-matrix question #1394 answers with `E0274`. This rule leaves those reads to it, so the one fault is never reported twice. After the `match`, every arm counts as written.

**REPL.** Each turn is checked as the body of the turn's agent, so the rule applies inside a turn exactly as in a file (a turn is one statement, so this matters for a statement that holds a block, such as a `for` loop whose body reads a name an `if` in it may not bind). Across turns nothing changes: the REPL keeps only the locals that hold a value when the turn ends, so `if flag: y = 1` with `flag` false leaves no `y`, and a later turn reading `y` gets the resolver's "not declared", as before.

**Which names.** Only names the body binds itself (with `=`, a destructuring, a `match` pattern, a `for` variable or a `parallel:` arm) are held to the rule. A parameter, a route's own values (`caller`, path parameters), a lambda's parameters and a `try ... else failure ->` name hold a value from where they begin. A parameter bound again in a branch keeps its value on the other path, so reading it after is accepted.

## Where it lives

`crates/corvid-types/src/checker/value_before_read.rs`, one responsibility: which names hold a value on every path to the line being checked. The checker already walks each body once, top to bottom, through the same control-flow points: `stmt.rs` for `if`, loops, `return`, `break` and `continue`; `match_check.rs` for arms; `ops.rs` for `and`, `or` and `try ... else`; `expr.rs` for lambdas. `branch_bindings.rs` (a name keeps one type inside a branch) hooks the same points for types, and its `read_local` and `bind_local` are where every read and binding of a local goes, so the new rule is called from there: one read path, one binding path, and no second walk of the tree that could disagree with the first about what a branch is.

Considered and set aside:

- **A separate pass over the syntax tree before checking.** It would repeat every decision about where paths part that the checker's walk already makes (what a `break` leaves, how a `match` starts each arm), which is the second copy the single-source rule forbids.
- **Folding it into `branch_bindings.rs`.** That file answers "which type does a name hold"; this answers "does it hold one at all". They share hooks, not state, and one responsibility per file keeps them apart.
- **Refusing at the binding instead of the read** ("`x` is bound only in this branch"). Many correct programs bind a name in one branch and read it only there. Only the read is wrong.
- **A default value.** Giving an unbound name zero or empty would turn a loud failure into a wrong answer, the opposite of what the language promises.

## Both engines

The checker runs before both engines, so `corvid run` and `corvid build` refuse the same program with the same `E0275` before either runs it. Neither engine changes: the interpreter's "unbound" error and the native side's "no variable for local" can no longer be reached by a program that passes the checker. A driver test checks a file program through the same compile function both commands use.

## Three tiers

- **Backend:** the refusal is in the one checker every backend program goes through, so a route, a job, an agent and a function get it alike.
- **Interface:** a page's script is generated from checked code; a page can no longer carry a read the checker would have let through.
- **AI:** an assistant calling a declared action runs checked code, so it can never reach the "unbound" stop a person never saw in testing. A coding assistant asking `corvid check` gets the path in words it can act on (bind before the `if`).

## Stability

Programs that compiled before are refused. Every refused program could stop at run time on some input with an internal error, so it is the stability page's "New refusals": a fix, listed in the release notes (`docs/releases/next-a-name-has-a-value-before-it-is-read.md`). Some refused programs never take the empty path (a flag that is always true in practice); the checker cannot know that, and the fix (a value before the branch) is one line.

## Slices

1. This one: the rule, `E0275`, checker tests for every construct, a driver test, the REPL test, the error reference.

## Out of scope

- Knowing that a condition is always true other than the literal `while true` (`while 1 == 1`, a constant): such loops are treated as able to run zero times.
- Telling a `match` with a `?` arm that leaves the agent from one that does not: an arm ending in `?` still counts as reaching the end of the `match`.
