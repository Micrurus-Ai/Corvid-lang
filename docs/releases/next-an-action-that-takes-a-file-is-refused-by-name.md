# An action that takes a file is refused by name

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`corvid build --target=server` names an action that takes a file, instead of an internal compiler error.** An action whose input holds `Upload<Format>` is not taken by either server yet; the refusal says so and points to a route that takes `body Upload<Format>`, which both servers take. The build's refusals point to `corvid serve` only for what `corvid serve` runs.
