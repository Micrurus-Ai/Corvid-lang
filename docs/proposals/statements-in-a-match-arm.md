# Statements in a match arm

Planned grammar for review. This follows the decision in [match as a statement](match-statements.md). Keep that proposal's distinction between doing work and choosing a value. The delivery plan below pairs the two execution paths in the same change.

## A delivery charge

A shop quotes prices in cents. Collection costs nothing. For a courier the shop charges by distance with a cap. Only that case needs several lines.

```corvid-planned
type Delivery:
    | Collect
    | Courier(distance: Int)

calc fee(delivery: Delivery) -> Int:
    match delivery:
        Collect -> return 0
        Courier(km) ->
            base = 400
            if km > 20:
                return base + 300
            return base + km * 15

agent main() -> Int:
    return fee(Courier(8))
```

The proposed program returns 520. The first matching arm runs once. A return leaves the enclosing calculation, agent or handler. A branch without a return continues after the whole match. No branch falls into the next arm.

## Decision

When a statement starts with `match`, allow a statement after the arrow or a newline and a nonempty indented block. Keep patterns and optional guards exactly as in a match expression. A guard sees the bindings of its pattern. A failed guard proceeds to the next arm. A guarded case alone cannot prove coverage.

Evaluate the subject once, even if several guards fail. Bind names only in the selected branch and its guard. Writes to outer variables follow the rules of `if`. An early return on every reachable path makes the next statement unreachable. A missing case still fails even if the agent returns after the match.

For `return match ...`, assignments and arguments, every arm still gives one expression. Preserve existing standalone expression matches and their checks when all arms are expressions. Do not silently reinterpret an existing program or discard a type error. Keep the current errors for a statement used where a value is required, with a suggestion to move the match onto a line of its own.

## Alternatives

* **Use the final expression of a block as its value.** This would also help an assignment, but introduces implicit returns in a language where a multi-line calculation writes `return`. It also needs a rule for a branch that exits the enclosing function. Leave value blocks for a separate decision.
* **Extract a helper.** This works today. It gives a reusable calculation a name, but a one-off sequence must take every local it reads as an argument.
* **Allow only a single return.** The delivery example would still need a separate helper.

## Interpreter and native code

Share pattern checking, coverage and guard resolution with expression matches. Give statement arms ordinary blocks in the intermediate representation. Reuse the branch analysis for definite assignment, grounding, approval scope and worst-case cost. An approval obtained in one arm cannot grant authority in another. A calculation cannot call an effectful tool just because it is inside a match.

The interpreter should evaluate the subject once and run the selected block with normal return propagation. Native lowering should keep that same value live through pattern tests and guards, branch to the arm and join only paths that continue. Release payloads and arm locals on guard failure, normal exit and early return using existing ownership rules. A failed guard must leave the next arm a valid subject. Both paths should trace the same effects in the same order.

## Delivery

Wait at least one working day after this proposal merges before implementing grammar. Share the spelling with the interface session during review.

1. Update the [grammar](../reference/grammar.md), parser, formatter and editor together. Test one-line arms, indentation, empty arms, nested matches and both existing value-position errors. Keep the feature unavailable to programs until execution and checking are ready.
2. Connect checking, lowering and both execution paths. In one test run identical source under the interpreter and as a built binary. Expect 0, 520 and 700 for collection, eight kilometres and twenty-one kilometres. Compare return values, observable calls and sources. Include an owned payload, a false guard and a subject with a counted effect.
3. Check missing cases, escaping bindings, conditional returns, forbidden effects and approval scope. Teach the book both forms with checked examples. No new pattern syntax, implicit block result or change to accepted expressions is planned. Follow [stability](../stability.md) for all existing programs.
