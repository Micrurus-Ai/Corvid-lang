# A failed call shows where it is written

This page is the record the next release's notes copy under its own heading, because what a program prints when it stops changed. It is not a release's notes by itself.

## What changed

- **A built program.** When a tool, connector, MCP or prompt call fails and nothing catches it, the binary used to print ``corvid: `fetch`: <what failed>`` or ``corvid: prompt `summarize`: <what failed>``. It now prints `error: <what failed>` and the lines that point at the call: the file, line and column, the line itself and a mark under the call. These are the same lines `corvid run` prints.
- **`corvid run`.** A run error names its file by its way from the project (`src/main.cor`), not by the path you typed, and shows the source as it was compiled.

The exit status is unchanged (1). What a library's host reads, and what a `show_each` row shows, are unchanged.

## Who is affected

A script or test that reads a built program's stderr for ``corvid: `<tool>`:`` or ``corvid: prompt `<prompt>`:``, or a `corvid run` error's path as typed.

## What to do

Match on the failure's own words, which are unchanged, or on the `error:` line.
