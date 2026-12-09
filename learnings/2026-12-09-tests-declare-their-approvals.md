# 2026-12-09: say what a test decides at an `approve`

```corvid
test refund_is_paid:
    approvals: approve all
    result = refund("o1")
    assert result == "refunded o1"
```

`approvals: approve all` or `approvals: deny all`, as the first line of a `test` or an `eval`, answers every `approve` its body reaches.

A test that reaches an `approve` without that line now fails straight away and tells you which approval and what to write. Before, `corvid test` waited for someone to type `y`, so in CI it could hang for ever.

A test that never reaches an `approve` needs nothing.
