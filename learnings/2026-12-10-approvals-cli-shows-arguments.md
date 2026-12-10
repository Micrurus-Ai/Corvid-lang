# 2026-12-10: `corvid approvals` shows what an approval asks for

Every `corvid approvals` command that prints an approval now includes the arguments of its `approve` statement:

```json
{"id": "serve-...", "status": "pending", "action": "CloseAsRefunded", "arguments": [7, "charged twice"], "required_role": "manager"}
```

Before, only the name was printed. The server's `/__approvals` answers and the approver's page show the same arguments.
