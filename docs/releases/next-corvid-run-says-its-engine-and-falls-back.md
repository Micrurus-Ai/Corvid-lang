# `corvid run` says which engine ran, and runs a program native code fails to build

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

- `corvid run <file> --show-engine` prints one line on stderr before the program starts, saying which engine runs it: `↻ running as native code`, or `↻ running via interpreter:` and why.
- `corvid check <file> --native` lists what native code cannot run in a program yet, one entry for each statement, with its agent and line, in the words `corvid run` and `corvid build` give. It exits 0 for a program with no errors.
- A program that `corvid run`'s check passes and the code generator then cannot build now runs on the interpreter. `corvid run` says so in one line on stderr, which names what could not be built and asks for a report, since the disagreement is a bug in Corvid. Before, the run stopped with `native codegen failed`.

## What to change

This changes what `corvid run` does for such a program.

- Plain `corvid run` used to exit 2 without running it. It now runs it on the interpreter and exits with the program's own status. Nothing of the program had run when the build failed, so nothing it does happens twice.
- `corvid run --target native` still refuses it, and now exits 1 with a sentence that starts ``error: `--target=native` refused:``, as it does for any program native code cannot run. Before, it exited 2 behind `native codegen failed`. A script that tested for 2 should test for 1, or for any status other than 0.

## What did not change

`corvid build` stops on such a program as before. A run as native code prints nothing new unless `--show-engine` is given. `corvid check` without `--native` prints what it printed before.
