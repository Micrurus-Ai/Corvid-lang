# A connector's operation is a tool to every rule

## What it is

An operation of a `connector` is called as a tool is, and declares the same effects. The effect analysis looked a tool up among `tool` declarations only, so it did not see an operation. The automated review of #1274 found one result: an action that calls a gated operation was refused its `@approval`. Checking each rule twice, once with a tool and once with an operation, found more:

- `@reversible` accepted an agent that calls an operation declared `reversible: false`, here or through an imported module.
- A model's answer read as a plain value before an operation gated on confidence was not refused. The gate then does not ask a person.
- A `mock` of an operation crashed the compiler. With that alone fixed, the test would have made the real request: the interpreter looked for a connector before it looked for a mock.

The budget had the same gap once, and was given a second lookup of its own.

## Decisions

- **One lookup.** `find_tool` answers for both ways of writing a tool, with what a rule judges: the effect and the effect row. The budget, the constraints, the confidence gate, the approvals and the provenance check all use it. The budget still asks separately how many requests one call makes, which only an operation has.
- **A mock comes before anything that does the work.**

## What it changes for a program that compiles today

An agent marked `@reversible`, or with another constraint, that reaches an operation breaking it is refused. So is a plain read of a model's answer in a program with a gated operation. Each broke a promise the source makes, so it is refused at once and not warned about first.

## Tested

- `operations_as_tools`: eight programs a rule refuses of a tool, and four it allows, each checked with a tool and with an operation. The answers are the same.
- An action that calls a gated operation declares `@approval`; an imported agent that reaches an irreversible operation is not `@reversible`; a mocked operation answers and sends nothing.
- Before the change, by hand with an earlier build: `@reversible`, here and through an imported agent, and the plain read before a gate were accepted, and the mock crashed the compiler. The new tests were not run on the old code.
- The library tests of `corvid-types` (828) and `corvid-vm` (353), and five of the driver's test files about connectors and mocks.
- The eight programs in the repository that declare a connector are answered as before.

## Not tested

A gated operation asking a person in a running program: only what the checker accepts and refuses was changed.
