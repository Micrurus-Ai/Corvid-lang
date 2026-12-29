# A built program builds JSON, and prints a JSON value

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What changed

`corvid build` builds a program that calls `json_object_new`, the `json_object_set_*` calls or `json_object_finish` from `std:json`. It also builds a program whose run returns a `JsonValue` or a `JsonBuilder`, alone or inside a record, list or result. It used to refuse each of these. The built program prints what `corvid run` prints and records the same result in a trace.

## Who is affected

A program that builds JSON with the builder, or returns untyped JSON from its run: `corvid build` now builds it, and `corvid run` runs it as native code instead of falling back to the interpreter. It also builds a program with a prompt or a tool of its own that takes or answers a `JsonValue`. `corvid build` still refuses a connector operation that sends or reads a `JsonValue`.

## What to do

Nothing.
