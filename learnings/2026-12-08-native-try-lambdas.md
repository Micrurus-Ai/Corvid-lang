# 2026-12-08: native try catches failures inside lambdas

A native build now compiles a `try` around code that calls a failing tool or prompt inside a lambda, such as `try items.map(fn (n) -> lookup(n)) else fallback`, and catches the failure as the interpreter does. Once one item has failed, no later item runs.
