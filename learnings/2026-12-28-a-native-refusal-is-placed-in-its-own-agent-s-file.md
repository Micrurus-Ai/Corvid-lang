# A build's refusal names the line in the right file when two files share an agent's name

When `corvid build` (or `corvid run --target native`, or `corvid check --native`) refuses something native code cannot build yet, it names the agent and the line. Before this change it could not tell which file the line was in when your program's own file and a module it imports each declare an agent of the same name, so it named no line at all:

```console
$ corvid build src/main.cor --target native
[E1001] error: `src/main.cor` cannot be built as native code yet: ... (in `nightly`)
```

It now names the line in the file the agent is written in:

```console
... (in `nightly`, counting.cor line 5)
```

The same holds for code inside a `match` arm, which Corvid may move into an agent of its own before building: the refusal still names your agent, in your file.

Nothing about which programs build has changed: only where the refusal says the problem is.
