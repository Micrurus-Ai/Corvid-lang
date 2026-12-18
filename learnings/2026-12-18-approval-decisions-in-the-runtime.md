# Approval answers have one home

What an approval page and its JSON answer (the list, one approval, approve and deny) is decided in the runtime, not in `corvid serve`. Nothing a user sees changed: every answer, status and refusal is the same as before.

This is groundwork. It lets a built server answer approvals exactly as `corvid serve` does, from the same code, which is the next step. Until then, a program with `@approval` is still refused at `corvid build` by name, and `corvid serve` is the way to run it.
