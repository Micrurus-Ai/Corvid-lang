# A connector carries untyped JSON in a built program

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What changed

`corvid build` builds a program whose connector operation takes or answers a `JsonValue`. It used to refuse it, saying the operation sends or reads a type with no native JSON form. The built program sends the same request and reads the same answer as `corvid run`.

## Who is affected

A program with a connector whose request or answer has no declared shape: `corvid build` now builds it, and `corvid run` runs it as native code instead of falling back to the interpreter.

## What to do

Nothing.
