# A built program shows where a run-time error happened

This page is the record the next release's notes copy under "What changed meaning". It is not a release's notes by itself.

## What changed

### A run-time error in a built program reads as `corvid run` shows it

A built program that stops on a run-time error now prints what the interpreter prints: `error:`, the interpreter's words for the error, then the file, line and column, with the source line marked. This covers division and modulo by zero, an `Int` that overflows, a `Float` that is not a finite number, a `Float` that cannot become an `Int`, `abs()`, `pow()` and `sqrt()` that fail, a `range` too large for a list, and a list read or written past its end.

| Before, a built program printed | Now it prints |
| --- | --- |
| `corvid: runtime error: modulo by zero, at line 3` | `error: arithmetic error: modulo by zero`<br>` --> src/main.cor:3:12`<br>`  \|`<br>`3 \|     return 7 % d`<br>`  \|            ^^^^^` |
| `corvid: runtime error: modulo by zero` (in an agent of an imported module, with no place) | the same lines, naming the module's file: ` --> src/counting.cor:2:12` |

The exit status is 1, as before. A script that reads a built program's standard error for `corvid: runtime error:` reads `error:` instead; the words after it are the interpreter's, the same on both engines.

Unchanged:

- A program compiled without its source text prints `corvid: runtime error: ` and the sentence, with no place.
- A failure held inside a built library's call reaches the host in the words it has always had, with the root file's line.
- A row a `show_each` cannot draw is marked and logged as before.

The reasons are in [the proposal](../proposals/a-native-run-time-error-shows-its-place.md).
