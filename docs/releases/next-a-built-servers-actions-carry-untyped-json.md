# A built server's actions carry untyped JSON

This page is the record the next release's notes copy under "What is new". It is not a release's notes by itself.

## What is new

### A built server's action takes and answers untyped JSON

An action that takes or answers a `JsonValue`, alone or in a record, builds as a server and answers as `corvid serve` does, and both describe it alike. Before, `corvid build --target server` refused it ("has no native JSON form"). A table column of a `JsonValue` is still refused by a built program.
