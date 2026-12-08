# 2026-12-08: native try catches failures in parallel arms

A native build now compiles a `try` around an agent whose `parallel:` block has an arm that can fail, and catches the failure as the interpreter does.
