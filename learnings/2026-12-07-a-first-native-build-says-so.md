# 2026-12-07: a first native build says so

With a C compiler installed, `corvid run` builds a native binary the first time it sees a program, which takes about ten seconds. It now tells you:

```text
↻ building this program's native binary; later runs reuse it
```

The next run of the same source starts at once and prints nothing. Without a C compiler, `corvid run` uses the interpreter and says that instead.

Installing on Windows also got much faster: the installer prints the download's size and no longer draws PowerShell's progress bar, which had been slowing the download from seconds to minutes.
