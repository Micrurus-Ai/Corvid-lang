# A built server's routes and jobs carry untyped JSON

This page is the record the next release's notes copy under "What is new". It is not a release's notes by itself.

## What is new

### A built server answers and reads untyped JSON

A route that answers a `JsonValue`, takes one as its body, or takes or answers a record holding one, builds as a server and answers as `corvid serve` does. A job whose agent takes or answers one runs in a built job runner. Before, `corvid build --target server` refused such a route ("has no native JSON form"), and a built job runner refused such a job.

An action that takes or answers a `JsonValue`, and a table column of one, are still refused by a built program, by name.
