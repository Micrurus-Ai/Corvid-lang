# A module's summary shows what it really does

`corvid import-summary`, `corvid audit` and `corvid package publish` each describe a module: for every exported agent, whether it needs a person, what it costs, and which effects it reaches. The description now follows the agent's calls the way the checker does, including a call written as a method and a call into a module it imports.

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

`corvid import-summary main.cor` now lists `pay (Agent) [approval_required, cost=$0.5000]`. Before this change it listed `pay` with no flags, as though it did nothing. A package published with this source now says the same in its registry index. A public agent that calls `flow.pay` from another module is described the same way.

The checker holds `import "./flow" requires @trust(...)` against this same description, so what a module is said to do and what the compiler holds it to cannot differ.

For packages:

- `corvid add` checks the project's package policy against the description made from the package's source, never the one in the index. A package the policy forbids is refused even when its index says less.
- A package published by an earlier release keeps verifying. Its signature is checked over the description its index carries, the one that was signed.
- `corvid package verify-registry` reports a package whose index description says less than its source does. Publishing it again writes the full description.

Not covered yet:

- A package's description comes from its source alone. A relative import inside a package, or a `corvid://` import of another package, is not followed there, because nothing in the source says where to find it. A pinned `https://` import is followed. `corvid import-summary` and `corvid audit` follow all of them, because they read the project's files.
