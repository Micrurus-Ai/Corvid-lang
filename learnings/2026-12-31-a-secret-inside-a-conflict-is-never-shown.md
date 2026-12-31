# A secret inside a `Conflict` is refused where the secret itself is

`corvid check` refuses `Conflict<Login>` at a route, an action, a prompt, a connector and `main` when `Login` holds a `Secret`, as it refuses `Login`. `Response<Login>` from a connector and `Conflict<Caller>` as an input are refused too.

Inside the program, such a value may go anywhere. To answer with a conflict, put a record without the secret in it.

[What stopped compiling, and why](../docs/releases/next-a-secret-inside-a-conflict-is-refused.md)
