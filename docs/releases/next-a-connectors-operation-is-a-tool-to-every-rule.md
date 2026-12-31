# A connector's operation is a tool to every rule

## Fixed

- **`@reversible` counts what a connector's operation does.** An agent that called an operation declared `reversible: false` was accepted.
- **A confidence gate on a connector's operation is seen when the program is checked.** A model's answer read as a plain value before it is refused, as before a gated tool, and an action that calls it may declare `@approval`.
- **A test can `mock` a connector's operation.** The compiler crashed.

## What stopped compiling

- An agent whose `@reversible`, or other constraint, is broken by a connector's operation it reaches. Take the promise off, or the call out.
- A model's answer read as a plain value in a program that gates a connector's operation on confidence. Keep it `Uncertain<T>`, or write `.ignoring_confidence()`.
