# A program starts with its only agent

This page is the record the next release's notes copy under its own heading. Which agent `corvid run` and `corvid build` start a program with changed for programs that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

A program starts with its own agent named `main`, or else with its only agent. Only agents count. A `calc`, an `action`, an imported module's agents and the agents the compiler makes for routes are not agents of the program. Before, every one of those counted.

- **Now starts:** a program with one agent and a calc, or with one agent that imports a module of agents. Before, `corvid run` and `corvid build` said it had "several agents and none is named `main`", and listed one.
- **Now refused:** a file whose only declaration is a `calc` or an `action`. Before, it was started with that calc or action. Now `corvid run` says "this program has no agent of its own for `corvid run` to start with; write an agent named `main`" and exits 1, and `corvid build` says the same for a built program.

## What to do

Nothing, unless a file is a lone `calc` or `action` run as a program. Then wrap it in an agent:

```corvid-fragment
calc doubled(n: Int) -> Int:
    return n + n

agent main() -> Int:
    return doubled(21)
```

A `calc` named `main` is still started.
