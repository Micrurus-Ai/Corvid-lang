# 2026-12-05: tools and approvals take a grounded number in a native binary

`corvid build` now compiles these with a grounded number:

```corvid
tool seen(n: Grounded<Int>) -> Grounded<Int> uses retrieval    # the tool receives {"value": 7, "sources": [...]}
approve Tallied(total)                                          # the approval shows the number
```

A tool whose parameter is declared `Grounded<Int>` receives the number with its sources, the same JSON `corvid run` sends. A tool whose parameter is a plain `Int` receives the bare number, as before.

Still on the interpreter only: a `match` on a number (plain or grounded), and a grounded parameter on an exported library function, which stays refused because a host has no sources to give.
