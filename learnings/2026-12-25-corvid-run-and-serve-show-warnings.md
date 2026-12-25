# `corvid run` and `corvid serve` show warnings

`corvid run` and `corvid serve` now print every warning `corvid check` prints, in the same words, before the program starts or the server listens:

```corvid
agent echo(n: Int, unused: Int) -> Int:
    return n

agent main() -> Int:
    return echo(1, 2)
```

```text
$ corvid run main.cor
[W0214] warning: `echo` never uses its parameter `unused`
   ╭─[main.cor:1:20]
   │
 1 │ agent echo(n: Int, unused: Int) -> Int:
   │                    ───┬──
   │                       ╰──── `echo` never uses its parameter `unused`
   │
   │ Help: remove it, or name it `_unused` to say it is unused on purpose
───╯

1 warning(s).
1
```

Before this, only `corvid check` and `corvid build` showed them, so a developer who only ran or served a program never saw a parameter nobody reads, a call to an MCP server nobody can approve, or a warning that will become an error in a later release.

- Warnings go to stderr. stdout holds the program's own output and nothing else, so `corvid run main.cor > out.txt` and scripts that read a run's output are unchanged. Above, `1` is on stdout and everything before it on stderr.
- A warning never stops a run or a serve. The exit code is the program's, as before.
- The same on the interpreter and in native code (`--target=interpreter`, `--target=native`, or the default).
- A run or serve that stops for an error shows the warnings beside its errors, as `corvid check` does.
- `corvid serve` compiles the program once, when it starts, so it shows the warnings once, before it listens. It does not reload on an edit; restart it to see the warnings of the edited program.
