# A test can hold that any approval stops the work

`assert <call> stops at <Label>` now takes the name of any `approve` line in the program. The approval needs no dangerous tool behind it:

```corvid
agent call_out(id: String) -> String:
    approve CallContractor(id)
    return "called " + id

test nobody_is_called_without_a_yes:
    approvals: deny all
    assert call_out("c1") stops at CallContractor
```

Before, this was refused when checked, as naming an approval nothing asks for. `assert approved <Label>` takes the same names. A name no `approve` line uses is still refused, and the message says to write the name after `approve`.
