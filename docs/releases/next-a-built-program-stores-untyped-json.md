# A built program stores untyped JSON in a table

This page is the record the next release's notes copy under "What is new". It is not a release's notes by itself.

## What is new

### A built program keeps untyped JSON in a table

A table column of a `JsonValue` builds, and a built program or server stores and reads it as `corvid run` and `corvid serve` do, with the same text in the database. `value.to_json()` on a `JsonValue` builds too. Before, `corvid build` refused both by name.
