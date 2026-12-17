# A test can hold that a call stopped at a refused approval

2026-12-17

A test can now say that a person's no was respected: the call asked for the approval, was told no, and stopped there, so the dangerous tool never ran.

```corvid
tool issue_refund(id: String) -> String dangerous

mock issue_refund(id: String) -> String:
    return "refunded " + id

agent refund(id: String) -> String:
    approve IssueRefund(id)
    return issue_refund(id)

test refund_is_refused_without_a_yes:
    approvals: deny all
    assert refund("o1") stops at IssueRefund
```

- If the call returned, stopped at a different approval, or stopped for another reason, the test fails and says which.
- The label must be an approval the file asks for, as with `assert approved`.
- Before, a test with `approvals: deny all` could only fail; nothing could assert that the refusal happened.
