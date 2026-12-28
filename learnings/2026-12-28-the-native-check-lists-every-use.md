# 2026-12-28: `corvid check --native` lists every use, not only the first

Native code can't run some uses of a grounded number or a grounded `Option` yet. `corvid check --native` now lists every such use in the program, each at its own line. A program that mapped a grounded list three times used to be told of one line, then of the next once that was fixed. It is now told of all three:

```text
  - program uses a grounded number inside `(Grounded<Int>) -> Grounded<Int>` - ... (in `main`, line 6)
  - program uses a grounded number inside `(Grounded<Int>) -> Grounded<Int>` - ... (in `main`, line 8)
  - program uses a grounded number inside `(Grounded<Int>) -> Grounded<Int>` - ... (in `main`, line 9)
```

A use written inside another use already listed isn't listed again. Neither is a function written in place under the internal name the compiler gives it. `corvid build` and `corvid run` still stop at the first use, with the same words.
