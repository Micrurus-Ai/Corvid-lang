# 2026-12-03: native builds no longer ignore prompt clauses

A native build used to ignore most prompt clauses silently, such as `with temperature`, guarded routes, ensembles and history, and could send a prompt to the wrong model. Now a program using one of them runs on the interpreter, and `corvid run --target native` names the clause. A plain prompt, or one with an unconditional `route: _ -> model`, runs natively and goes to that model.
