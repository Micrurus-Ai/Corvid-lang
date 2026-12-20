# 2026-12-21: a test calls an action as a signed-in person

```corvid-fragment
action owner(by: Caller) -> String requires permission("board.edit"):
    return by.display_name

test editor_takes_credit:
    caller:
        id: "ana"
        display_name: "Ana"
        permissions: ["board.edit"]
    assert owner() == "Ana"

test reader_cannot:
    caller:
        id: "lee"
        display_name: "Lee"
        permissions: ["board.view"]
    assert refused owner() because forbidden

test visitor_must_sign_in:
    caller: signed_out
    assert refused owner() because signed_out
```

A test says who is calling with a `caller:` line at its top, beside `approvals:`. The test calls the action without its `Caller`; the line fills it in, as a server fills it in from the signed-in person. `roles` (optional) grant what the program's `identity` block gives them, and `tenant` (optional) fills `by.tenant`.

Each call the test writes to an action is decided by the action's `requires` first, by the same code `corvid serve` uses, before the action does anything. A refusal the test did not expect fails it with the reason: "`owner` was refused: Lee lacks permission `board.edit`". `assert refused <call> because forbidden` or `because signed_out` holds a refusal and fails, saying what happened, when the call was let through or refused for the other reason.

Before, an action that takes a `Caller` could not be called from a test at all ("expected 1 argument"), and a test that called any other action skipped its `requires`. A test with no `caller:` line still calls actions as before; one that calls an action taking a `Caller` is told to add the line, and shown one.

Not yet: an `eval` cannot have a `caller:` line, and no `requires` names a tenant, so `tenant` only fills `by.tenant`.
