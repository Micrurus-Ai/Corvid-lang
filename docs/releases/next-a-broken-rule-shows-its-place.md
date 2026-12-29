# A broken rule shows its place in a built program

This page is the record the next release's notes copy under its own heading, because what a built program prints when it stops changed, and because a program with a type from an imported module could have run the wrong rule. It is not a release's notes by itself.

## What changed

### A built program prints where a rule was broken

A built program that stops on a value that breaks a rule now prints what `corvid run` prints: `error:`, the rule's sentence, and the file, line and source line.

| Before, a built program printed | Now it prints |
| --- | --- |
| `corvid: runtime error: `` `Order.qty` ``: Write a number between 1 and 10 (this value is 40, which `between(1, 10)` refuses)` | `error: ` and the same sentence, then ` --> src/main.cor:6:9` and the source line, marked |

The exit status is 1, as before. A built server's log, a program compiled without its sources, and a failure held inside a library's call are unchanged.

### An imported type runs its own rule

A record of a type declared in an imported module, whose field has a rule of your own (`where valid_sku`), now runs that rule on both engines. Before, `corvid run` could run a different `calc` of the root file and keep a value the rule refuses, or stop saying the rule was not compiled; `corvid build` did not compile such a program.

## Who is affected

A script that reads a built program's standard error for `corvid: runtime error:` when a rule is broken. A program whose imported types have rules of their own: values the rule refuses now stop the run, as they always should have.

## What to do

Read `error:` where you read `corvid: runtime error:`. The sentence after it is unchanged.
