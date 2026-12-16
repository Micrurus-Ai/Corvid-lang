# A build with no `main` says so plainly

2026-12-16

`corvid build` starts a built program at its only agent, or at the agent named `main`. When a program has several agents and none is named `main`, the build now says:

```text
this program has several agents and none is named `main`, so a built program has no agent to start with. Name one of them `main`. Its agents: first, second
```

The list holds the agents written in the program's own file. It used to list every agent of every imported module too, behind the words "native codegen does not yet support".
