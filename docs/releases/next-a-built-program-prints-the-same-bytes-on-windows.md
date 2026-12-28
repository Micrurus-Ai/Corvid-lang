# A built program prints the same bytes on Windows

This page is the record the next release's notes copy under "What changed meaning". It is not a release's notes by itself.

## What changed

### On Windows, a built program ends a line with `\n`, as the interpreter does

A program that `corvid build` makes, and `corvid run` when it picks native code, now writes to standard output and standard error the bytes the program gave: a line ends with one line feed (`\n`), and a line feed inside the program's own text stays one. This is what `corvid run --target interp` has always written, on every platform, and what a built program has always written on Linux and macOS.

| On Windows, `agent main() -> String: return "first\nsecond"` | Before | Now |
| --- | --- | --- |
| `corvid run --target interp` | `first\nsecond\n` | `first\nsecond\n` |
| the built program, and `corvid run` on native code | `first\r\nsecond\r\n` | `first\nsecond\n` |

Before, a built program on Windows wrote a carriage return and a line feed (`\r\n`) for each line feed, including those inside a `String` the program returned, so the same program printed different bytes on the two engines, and a page or a JSON text it printed was not the text it held.

The same holds for what the built program's own runtime writes to standard error, such as the counts `CORVID_DEBUG_ALLOC` asks for.

**What to do.** Nothing, for a program read in a terminal or by anything that reads lines: Windows terminals and line readers take `\n`. A script that split a built program's output on `\r\n`, or compared it with text holding `\r\n`, should split on `\n`. A program that needs `\r\n` in its output writes `\r\n` in its text, and gets exactly that on both engines.

Unchanged: Linux and macOS, the interpreter on every platform, and what a server sends.
