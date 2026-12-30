# A database parameter of an unknown kind is refused

Readiness 384. `DbValue::from_param` turned any kind it did not know into `NULL`, on both engines, and a test held that it did. A typing mistake therefore stored a missing value.

`DbValue::from_params` now answers an error that names the parameter by its place and lists the five kinds. A parameter whose value is missing, such as a number JSON cannot hold, is refused too. Both engines call this one function, and give its words as the call's `Err`, before the statement is recorded or sent.

This is a fix by [the stability rules](../docs/stability.md): the reference already said never to build a parameter with another kind.

**Not changed.** `db_param(name, kind, redacted)` describes a parameter and holds no value, so binding a `"String"` made by it stores the empty text. The reference now says so.

**Tested, on Linux:** the runtime's database tests, the replay quarantine tests, and one program on both engines, which writes with the kind `Text`, asks with `text` and then counts. With the old rule in place the same test shows the row stored with nothing in it.
