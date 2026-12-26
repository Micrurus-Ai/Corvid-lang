# A schedule's target is checked as the call it makes

A `schedule` line is now checked as the call each of its runs makes:

```corvid
import "./counting" use nightly as overnight

schedule "0 2 * * *" zone "UTC" -> overnight(7):
    missed: skip
    retries: 0
```

- The target is found the way a call finds its agent: in this file, or in the module a `use` name (or a `use ... as` name) brings it from.
- Its arguments are checked against the agent's parameters. `-> overnight("seven")` for `nightly(n: Int)` is refused when the program is checked, not when a job fires.
- A target that names nothing is refused as any unknown name is, with the agent it is nearest to: `undefined name `nightyl``, "did you mean `nightly`?".
- A target that is not an agent is refused (`E0284`): "a schedule runs an agent, and `send_report` is a tool". Each run is a job, and a job runs an agent: write an agent that calls the tool, and schedule the agent.

`corvid schedule run` runs the agent the target names, by the agent's own name. A schedule of an agent imported under another name once named its jobs by that other name, which no agent has, and every fire was skipped. It runs now, on the interpreter and with `[jobs] run = "native"`.

What the application contract lists for a schedule (`runs`, `action`) and what `corvid graph` and `corvid audit` show still say the name as the source writes it. A schedule of an action in another module names no `action` in the contract, since a module's actions are not served.
