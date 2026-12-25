# `corvid build` shows the warnings `corvid check` shows

`corvid build` now prints every warning `corvid check` prints, in the same words, before it says what it built:

```corvid
agent echo(n: Int, unused: Int) -> Int:
    return n

agent main() -> Int:
    return echo(1, 2)
```

```text
$ corvid build main.cor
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
built: main.cor -> target/bin/main
```

Before this, `corvid build` printed only errors, so a developer who only built never saw a parameter nobody reads, a call to an MCP server nobody can approve (W0103), or a warning that will become an error in a later release.

- A warning never stops a build. The build succeeds or fails exactly as before.
- Warnings go to stderr. What a build prints on stdout (`built: ...`, `handler: ...`, `loader: ...`) is unchanged.
- Every target shows them: `native` (the default), `jobs`, `server`, `wasm`, `cdylib`, `staticlib`, and `web` (for `src/main.cor`).
- A build that stops for an error shows the warnings beside its errors, as `corvid check` does.

`corvid run` and `corvid serve` show them too (see the entry of the same day, `corvid run` and `corvid serve` show warnings).
