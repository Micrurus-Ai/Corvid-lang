# A built program prints the same bytes on Windows

A program built with `corvid build`, or run as native code by `corvid run`, now writes on Windows the bytes the interpreter writes: a line ends with `\n`, and a `\n` inside the program's own text stays `\n`. Before, a built program there wrote `\r\n` for each one, so a page or a JSON text it printed was not the text it held, and the two engines disagreed. A program that wants `\r\n` writes it in its text. See [the release record](../docs/releases/next-a-built-program-prints-the-same-bytes-on-windows.md).
