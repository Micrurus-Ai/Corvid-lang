# A tool, prompt or agent called as a method counts toward its caller's limits

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What changed

A tool, prompt or agent declared in an `extend` block and called as a method, `account.drain()`, now gives its caller what it does, as the same declaration called by name, `drain(account)`, always did:

```corvid
effect transfer_money:
    cost: $0.50
    trust: human_required

type Account:
    id: String

tool move_money(id: String) -> Nothing dangerous uses transfer_money

extend Account:
    agent drain(account: Account) -> Nothing:
        approve MoveMoney(account.id)
        return move_money(account.id)

@budget($0.10)
@trust(autonomous)
agent tidy_up(account: Account) -> Nothing:
    return account.drain()
```

| | Before | Now |
| --- | --- | --- |
| `@trust(autonomous)` on `tidy_up` | compiled | refused: `trust` is `human_required` |
| `@budget($0.10)` on `tidy_up` | compiled | refused: `cost: $0.500 > $0.100 budget (path: move_money ($0.500))` |
| a route that reaches a dangerous tool through a method with no `approve` on the way | named only the tool's own missing approval | also names the route that reaches it |
| `@budget` reaching a prompt method routed to a billed model with no price | compiled | refused, as for a prompt called by name |

The same holds for an effect constraint of any other dimension, for the model capability a prompt method requires, and for an agent that reaches a method through another agent or another method.

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals": each of these programs broke a limit it declared, and the compiler did not see it. No correct program is affected, so there is no warning period.

## Who is affected

A program whose agent has a `@trust`, `@budget` or other effect constraint and calls, directly or through other agents, a method that does more than the constraint allows. None of this repository's examples, corpus programs or `std` modules does; `corvid verify --corpus tests/corpus` diverges as before, only on its deliberate fixture.

## What to do

Do what the message says, as for the same call written by name: raise the limit, move the call out of the limited agent, or give it the approval it needs.
