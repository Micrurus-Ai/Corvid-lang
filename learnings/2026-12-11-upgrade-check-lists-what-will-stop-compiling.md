# 2026-12-11: `corvid upgrade check` lists what will stop compiling

Before you upgrade, ask the release you are on what must change:

```console
$ corvid upgrade check .
corvid upgrade report
finding_count: 2
main.cor:1 [deprecation] W0211 occurrences=1 replacement=corvid upgrade apply
  `fn` is now `calc`: write `calc double`
main.cor:5 [deprecation] W0212 occurrences=1 replacement=corvid upgrade apply
  a lambda is written without `fn` now: `x -> ...` or `(a, b) -> ...`
```

Each line is something a later release will refuse, with its file and line. `replacement=corvid upgrade apply` means that command rewrites it for you; `manual review` means you change it by hand.

```console
$ corvid upgrade apply .
$ corvid upgrade check .
corvid upgrade report
finding_count: 0
```

The check exits with 1 while anything is listed and 0 when nothing is, so a CI step can hold a project to "ready for the next release". Add `--json` for a list a program reads.

Why the list is complete: anything that will stop compiling is a warning first, for at least two releases and six months ([what may change](../docs/stability.md)). So the release you have already knows what the next one may refuse.

A file that does not compile cannot be listed in full. The check reports it as `[unchecked]` and fails; fix its errors and check again.

`corvid upgrade apply` makes the same rewrite `corvid fmt` makes, and proves the rewritten file is the same program before it writes it.
