# A program with no `main` is told alike by `corvid run` and `corvid build`

A program with several agents and none named `main` is now refused in one sentence by `corvid run`, whichever engine it would use, and in the matching sentence by `corvid build`. The list of agents holds agents only, not calcs or actions. A program with a server, or with actions, is given the command to paste:

```console
$ corvid run shop.cor
error: this program declares a server. Serve it with:
    corvid serve shop.cor
`corvid run` starts with an agent named `main`, and this program has none. Its agents: greet, other
```

Before, plain `corvid run` printed the build's sentence after "native codegen failed", and `corvid run --target interp` said to name the agent with an `--agent` flag that `corvid run` does not have.
