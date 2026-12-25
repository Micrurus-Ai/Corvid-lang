# A route that reaches a dangerous tool through an imported agent is named

A route, a schedule or an exported agent that can reach a `dangerous` tool with no `approve` on the way is named with `E0110`. That now holds when the agent on the way is in a module the file imports, as it did when the agent was in the same file.

`refunds.cor`:

```corvid
public type Receipt:
    id: String

public tool issue_refund(id: String) -> Receipt dangerous

public agent refund(id: String) -> Receipt:
    return issue_refund(id)
```

`main.cor`:

```corvid
import "./refunds" use refund, Receipt

traces: none

server refund_api:
    route POST "/refunds/{id}" -> json Receipt:
        return refund(path.id)
```

`corvid check main.cor` and `corvid build main.cor` both say, at `refund(path.id)` in `main.cor`:

```text
error[E0110]: `route POST /refunds/{id} on server `refund_api`` can reach dangerous tool `issue_refund` without a reachable approval contract
```

as well as `E0101` at the unapproved call in `refunds.cor`, which was said before. The walk follows a `use` name, an `alias.name` call, an agent's method calls inside its module, and a module's own imports, any number of modules deep.

No program that compiled before is refused: the unapproved dangerous call was already refused in its own module (`E0101`). What is new is that the entry point that reaches it is named too.

Still not followed: a `schedule` whose target is an agent imported by `use`. Neither this check nor the served-question check (`E0747`) looks for the target outside the file.
