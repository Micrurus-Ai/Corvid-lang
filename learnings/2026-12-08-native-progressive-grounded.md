# 2026-12-08: native grounded answers carry the model's confidence

In a native build, a grounded prompt answer now carries the model's own confidence, capped by what the prompt declares and by its grounded arguments, as on the interpreter. Before, it carried the prompt's declared confidence however unsure the model was.

A `progressive` prompt with a grounded argument now runs natively, and its stages see the same confidence on both tiers.
