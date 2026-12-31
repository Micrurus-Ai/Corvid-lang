# A secret a tool returns is not written to the trace

A tool or an imported Python function declared to return a `Secret` fails when it answers with one: only the program's own secret tools can make a `Secret`. The trace now holds the failure and not what the tool sent.

When the declared type can hold a `Secret` and the answer fits without one, the trace holds the fields the type names. A field it does not name is left out.

To get a secret, read it with `secret(name)` from `std:secrets`, or take it as a parameter.

[Traces written by an earlier release](../docs/releases/next-a-secret-a-tool-returns-is-never-recorded.md)
