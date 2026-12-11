# 2026-12-10: piping a command into `head` no longer looks like a crash

```sh
corvid migrate status | head -1
```

ends quietly once `head` has its line, with exit status 141, as other command-line tools do. Before, it printed "failed printing to stdout: Broken pipe" and "worker thread panicked".

What the command was asked to do before it printed is done: `corvid migrate up | head -1` still applies the migration.

`corvid serve` is unchanged: it keeps running if whatever was collecting its log goes away.
