# A schedule's target is checked when the program is checked

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What changed

A `schedule` line is now checked as the call each of its runs makes. Three kinds of schedule that `corvid check` accepted are now refused:

```corvid
agent nightly(n: Int) -> Int:
    return n + 1

tool send_report(id: String) -> String

schedule "0 2 * * *" zone "UTC" -> nightyl(1):
    missed: skip
    retries: 0
```

| Schedule | Before | Now |
| --- | --- | --- |
| `-> nightyl(1)`, a name declared nowhere | accepted | `E0301`: undefined name `nightyl`, with "did you mean `nightly`?" |
| `-> nightly("seven")` or `-> nightly(1, 2)`, arguments that do not fit the agent | accepted | `E0208` (wrong type) or `E0201` (wrong number of arguments) |
| `-> send_report("r-1")`, a tool, prompt, calc or type, of this file or imported with `use` | accepted | `E0284`: a schedule runs an agent, and `send_report` is a tool |

The target is found where a call finds its agent: in this file, or in the module a `use` name brings it from, including a `use ... as` name.

Also changed, without a new refusal: `corvid schedule run` names each job by the agent the target resolves to. A schedule of an agent imported under another name (`import "./counting" use nightly as overnight`, then `-> overnight(1)`) now runs `nightly` at each fire, on the interpreter and with `[jobs] run = "native"`. Before, every fire was skipped.

## Why

None of these schedules ever ran a job. `corvid schedule run` looks a job's agent up by name and skips a job whose name matches no agent. A target that names nothing, or names a tool, matched no agent, so every fire was skipped and counted as `skipped`, with no error. Arguments that did not fit the agent failed at every fire. The checker now says so before the program runs.

## Who is affected

A program with a `schedule` whose target is misspelled, is not an agent, or is given arguments that do not fit its agent. No program in `examples/` or `tests/corpus` has one.

## What to do

- For `E0301`: correct the name to the agent's, or import the agent with `use`.
- For `E0208` or `E0201`: pass literal arguments that match the agent's parameters, in order.
- For `E0284`: declare an agent that calls the tool, prompt or calc, and schedule that agent:

```corvid
agent nightly_report() -> String:
    return send_report("r-1")

schedule "0 2 * * *" zone "UTC" -> nightly_report():
    missed: skip
    retries: 0
```
