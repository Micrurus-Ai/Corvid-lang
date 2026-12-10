# `match` as a statement

Market readiness, item 20a. Status: decided, to build.

## The problem

A `match` arm is one expression. Logic that needs a few lines in one case has to leave the match:

```corvid
agent shipping(order: Order) -> Cents:
    return match order.speed:
        Standard -> standard_rate(order)
        Express -> express_rate(order)
        Pickup -> 0

agent express_rate(order: Order) -> Cents:
    if order.weight > 20:
        return 2500
    return 1200 + order.weight * 40
```

`express_rate` exists only because the arm could not hold an `if`. Writing `Express -> return ...` or an indented block is refused (`E0058`, `E0059`, which say what to write instead). The refusals are clear now, but the limit is real: every other branching construct in Corvid, `if` and `for`, holds statements.

## The design

`match` on a line of its own is a statement, and its arms hold statements, exactly as the branches of `if` do:

```corvid
agent shipping(order: Order) -> Cents:
    match order.speed:
        Standard -> return standard_rate(order)
        Express ->
            if order.weight > 20:
                return 2500
            return 1200 + order.weight * 40
        Pickup -> return 0
```

- An arm is `pattern -> statement` on one line, or `pattern ->` followed by an indented block.
- `return` in an arm returns from the agent, as it does inside `if`.
- Names bound by the pattern are in scope in the arm, and only there.
- The match must cover every case, as today. A statement match whose every arm returns ends the agent, so nothing is needed after it; the checker knows this as it does for `if`/`else`.

`match` where a value is expected is unchanged: `x = match ...`, `return match ...`, an argument. There an arm is one expression and gives the value.

```corvid
label = match order.speed:
    Standard -> "3 to 5 days"
    Express -> "tomorrow"
    Pickup -> "ready in an hour"
```

So the rule a reader needs is one they already have from `if`: on its own line it does things; where a value is expected it gives one.

## Why this form

- **No new idea.** A statement match behaves as `if`/`elif` over patterns. Nothing is added about what a block's value is.
- **One obvious way for each need.** To choose a value, the expression form. To do different things, the statement form. A statement match with one expression per arm (`Standard -> log("slow")`) is the expression form used as a statement, which already works, and means the same.
- **The errors we shipped become the feature.** `E0058` and `E0059` go away in statement position. In value position `E0058` stays (a value arm cannot `return`), and `E0059` becomes "a `match` that gives a value has one expression per arm; to run statements, put the `match` on its own line and assign inside the arms".

Considered and not chosen:

- **A block arm whose last expression is its value** (as in Rust). It adds a rule Corvid has nowhere else: agents and `calc` return with `return`. A reader would have to learn when a bare last line is a value.
- **`yield`-like keyword to give an arm's value from a block** (`give x`). A new keyword for something the statement form plus assignment already does.
- **Only allowing `return` in arms.** It fixes the one message and leaves the real limit.

## Composition with the guarantees

- **Effects and cost.** An arm's statements are checked and costed by the rule `if` branches follow, through the same code, so `@budget` stays sound.
- **Provenance.** A value assigned in different arms is grounded by the rule for a value assigned in different `if` branches.
- **Replay.** Nothing new is recorded: which arm ran follows from recorded values.
- **Approval.** An `approve` inside an arm is a boundary like any other statement.
- **`calc`.** A statement match is allowed in a `calc`; its arms follow the same purity rules as the rest of the body.

## How it is built

1. **Syntax.** `Stmt::Match { scrutinee, arms }`, each arm a pattern, an optional guard and a `Block`. The parser chooses the statement form when `match` starts a statement. Grammar reference and drift test updated; the formatter and the editor grammar follow.
2. **Checking.** Patterns, guards and exhaustiveness are the expression form's own functions, called from one place for both. Return analysis treats the arms as branches.
3. **Lowering and the interpreter.** An IR statement with block arms, sharing the pattern-test code with the expression form.
4. **Native code.** The same IR on the native tier, with the parity tests the expression form has.
5. **Docs.** The syntax chapter and the tutorial show both forms; `E0058`/`E0059` texts updated.

Each slice is its own pull request with tests. Until slice 4 lands, a program with a statement match is refused on the native tier by name and runs on the interpreter; the reference says so.

## Three tiers

One grammar for all three: a route handler, a page's logic and an agent's steps branch on a sum type the same way. The compiler's exhaustiveness check reaches every tier, so adding a variant points at every statement match that must handle it, in a screen as in an agent.

## Tests

- A statement match with a one-line arm, a block arm and a guard, on both tiers, for sum types, literals and records.
- `return` in an arm returns from the agent; a match whose every arm returns needs nothing after it; one arm that falls through requires a `return` after the match.
- A name bound in an arm is not visible after the match.
- A missing case is refused, as for the expression form.
- Cost and grounding across arms match the same program written with `if`/`elif`.
- The expression form's tests pass unchanged.
