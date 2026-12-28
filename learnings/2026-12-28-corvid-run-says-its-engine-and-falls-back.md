# `corvid run` says which engine ran, and `corvid check --native` lists what keeps a program off native code

`corvid run` runs a program as native code when native code can run all of it, and on the interpreter otherwise. You can now ask which:

```console
$ corvid run src/main.cor --show-engine
↻ running as native code
42
```

And you can ask what keeps a program on the interpreter, all of it at once, with each agent and line:

```console
$ corvid check src/main.cor --native
ok: src/main.cor — no errors
native code cannot run this program yet; `corvid run` runs it on the interpreter. What it cannot run:
  - a `Map<String, List<Float>>` has `List<Float>` values, ... (in `main`, line 4)
  - program calls tool `lookup` - pass `--with-tools-lib <path>` ... (in `main`, line 5)
```

The list is what `corvid run` and `corvid build` check before a build. Sometimes that check passes a program the code generator then cannot build. That is a bug in Corvid, and your program is correct: plain `corvid run` now runs it on the interpreter and prints one line that says so and asks you to report it. `corvid run --target native` and `corvid build` still refuse it.

A use of a grounded number, a grounded `Option` or a name bound again with another type is listed at its first place only.
