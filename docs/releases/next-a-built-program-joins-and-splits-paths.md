# A built program joins and splits paths

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What changed

`corvid build` builds a program that calls `std:path` (`path_join`, `path_parent`, `path_filename`, `path_extension`, `path_is_absolute`). It used to refuse it, saying the module runs on the interpreter only. The built program gives the answers `corvid run` gives.

## Who is affected

A program that calls `std:path`: `corvid build` now builds it, and `corvid run` runs it as native code where it used to fall back to the interpreter.

## What to do

Nothing.
