# 2026-12-04: native traces show which route chose a prompt's model

A natively built program now records the same `ModelSelected` trace event as the interpreter when a prompt's `route:` chooses a model: the model, the arm that chose it and the call's estimated cost. `corvid observe` and replay see the same selection whichever way the program ran.
