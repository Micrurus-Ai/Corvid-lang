# 2026-12-09: `fn` is now `calc`

A function that only computes is declared with `calc`:

```corvid
calc priority_name(p: Int) -> String:
    return if_high(p)

calc if_high(p: Int) -> String:
    return "high"
```

`calc` means what `fn` meant: the body may call other calcs and built-in methods, and nothing that talks to the world (no tools, prompts, agents or approvals). `public calc` and `public(package) calc` export one.

Your programs keep working. `fn` still compiles in this release, with a warning:

```
W0211: `fn` is now `calc`: write `calc priority_name`
```

It stops compiling in the next release. `corvid fmt` will rewrite it for you once the formatter's part of this change lands; until then, change the word by hand or leave the warning.

`calc` is a keyword only at the start of a declaration. A variable, a field or a parameter called `calc` still works.

Lambdas (`fn (x) -> x + 1`) are unchanged for now; their new form comes next.
