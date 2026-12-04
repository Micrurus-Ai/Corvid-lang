# 2026-12-02: Compiled programs read the failure too

A compiled program whose `try` fallback reads the failure (`else failure -> …`) now runs natively, and reads the same `Failure` the interpreter does:

- the same kind and call, for every failure;
- the same message for a failing tool or a timeout.

Before, such a program ran on the interpreter. The only limit left is JSON: a `Failure` has no JSON form until the application contract publishes it.
