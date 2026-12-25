# A module's summary shows what it really does

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What changed

A module's summary is what `corvid import-summary` and `corvid audit` show for it, and what `corvid package publish` puts in a registry index and signs. It was made when the module was loaded, before it was checked, so it did not follow a call written as a method or a call into a module it imports. An agent that wired money through a method was summarised as doing nothing:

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

| `corvid import-summary` for `pay` | Before | Now |
| --- | --- | --- |
| needs a person | not shown | `approval_required` |
| cost | not shown | `cost=$0.5000` |

The same holds for a public agent that calls an agent in a module it imports. The summary is now made from the checker's own analysis, the one `import ... requires @trust(...)` is held to, so the summary, the checker and the registry say the same thing.

## Which rule applies

[What may change, and how you will be told](../stability.md), "What is not covered": the summary contradicted what the module does, which is a bug, and it is fixed. Two things follow from it:

- **`corvid add` may refuse a package it took before.** The project's package policy is checked against the summary made from the package's source. A package whose agents reach an effect through a method, which the policy forbids, is now refused, as it should always have been ("New refusals").
- **A package already published keeps verifying.** Its signature is checked over the summary its index carries, the one its publisher signed. What `corvid add` records in `Corvid.lock` is the summary made again from the source.

## Who is affected

- A registry whose index was published before this release, holding a package whose agents call a method or a further import that reaches an effect. `corvid package verify-registry` now reports that package's index summary as not matching its source. Publish the package again to write the full summary.
- A project whose package policy forbids what such a package does.

## What to do

For a registry, run `corvid package publish` again for each package `verify-registry` names. For a project, read what the summary now shows and decide whether to keep the package.
