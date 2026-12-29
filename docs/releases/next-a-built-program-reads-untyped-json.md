# A built program reads its database's rows and untyped JSON

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What changed

`corvid build` builds a program that calls `db_query_rows` from `std:db`, or `json_parse` and the `json_get_*` reads from `std:json`, and a program that keeps a `JsonValue` in a variable, a list or a record. It used to refuse each, saying it runs on the interpreter only. The built program gives the answers `corvid run` gives, and records the same calls in a trace.

## Who is affected

A program that reads rows or untyped JSON: `corvid build` now builds it, and `corvid run` runs it as native code where it used to fall back to the interpreter. The JSON builder (`json_object_new` and the `json_object_set_*` calls), a run whose result is a `JsonValue`, and a prompt or a tool of the program's own that sends or reads one, are still refused by `corvid build`.

## What to do

Nothing.
