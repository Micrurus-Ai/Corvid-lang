# A method called inside an imported module counts toward its caller's limits

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What changed

A tool, prompt or agent called as a method, `account.drain()`, counted toward its caller's limits only when the call was written in the file being checked. Written inside an imported module, it was not followed. Now it is:

```corvid
# flow.cor
effect needs_person:
    trust: human_required

effect costly:
    cost: $0.50

public type Account:
    id: Int

tool wire(amount: Int) -> Int uses needs_person, costly

extend Account:
    agent drain(account: Account) -> Int:
        return wire(account.id)

public agent pay(account: Account) -> Int:
    return account.drain()
```

```corvid
# main.cor
import "./flow" use pay, Account

@budget($0.10)
@trust(autonomous)
agent bot(account: Account) -> Int:
    return pay(account)
```

| | Before | Now |
| --- | --- | --- |
| `@trust(autonomous)` on `bot` | compiled | refused: `trust` is `human_required` |
| `@budget($0.10)` on `bot` | compiled | refused: the worst case, `$0.50` for `wire`, is over the budget |
| the same agent in a module that another file imports | compiled | refused, in that module |

The same holds for every other effect constraint, for a call gated on confidence, and for an action, route or job that reaches `ask` through a method in an imported module (`E0747`).

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals": each of these programs broke a limit it declared, and the compiler did not see it. No correct program is affected, so there is no warning period.

## Who is affected

A program whose agent has a `@trust`, `@budget` or other effect constraint and calls an imported agent that, in its own module, calls a method that does more than the constraint allows.

## What to do

Do what the message says, as for the same call written in one file: raise the limit, move the call out of the limited agent, or give it the approval it needs.
