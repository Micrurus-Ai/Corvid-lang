# A served action cannot ask a terminal

Readiness item 393, found with 379 (#1298).

## The problem

`ask` and `choose` put a question to the person at the terminal that ran the program. Since #1298, a job or a served request that reaches one is refused by name, but only when the question is reached. The program passes `corvid check`, starts under `corvid serve`, and fails in production on the request that takes that branch.

## The decision

An action, a route and a scheduled job that can reach `ask` or `choose`, through any agent it calls in its file or in a module it imports, is refused when it is checked: error `E0747`. `corvid check`, `corvid serve` (before it listens) and `corvid build` all run the checker, so all three refuse it with one sentence:

```corvid
agent pick_team() -> String:
    return choose(["north", "south"])

action sort_ticket(text: String) -> String requires anyone:
    return text + pick_team()
```

```text
[E0747] error: action `sort_ticket` asks a person at the terminal (`sort_ticket` → `pick_team` → `choose`), and no one can answer: a request's caller is at a page or a client, not at the server's terminal
help: take the answer as an input, so the page or client asks the person for it: a parameter of the action, or a path, query or body field of the route; for a person's yes or no on a step, use `approve` with an `@approval(...)` policy. `ask` and `choose` are for a program run at a terminal with `corvid run`
```

A scheduled job's reason is "a job has no person waiting on it", and its help says to give the answer as an argument in the `schedule` line.

### What counts

- **Refused:** an `action` (a person, an assistant, a job queue and a page all call it, none at the server's terminal), a `route` of a `server`, and the agent a `schedule` runs. An action a schedule runs is refused once, as the action.
- **Allowed:** `main`, and any agent only a terminal run calls. A `public` agent is not refused: it is a library's agent, and the code that calls it decides where it runs.
- **Not seen at check time:** an agent queued by name through the host's queue interface is known to be a job only when it is queued. Its question is still refused when reached (#1298).

### How reach is decided

By the effect analyzer: `effects::person_question_in_block` walks with the same body collector (`collect_body_effects`) and the same resolution of a call into another module (`imported_target`) that decide whether an agent reaches the `human` effect, so the two can never disagree. It only keeps the way there, breadth first, so the way named is the shortest. A question is the built-in `ask` or `choose`; an agent of one's own named `ask` is not one, and neither is `uses human` in an effect row.

## The three tiers

- **Backend:** the server never starts with a request that is bound to fail.
- **Interface:** the fix the error gives is the one that makes the interface do the asking: an action input becomes a form field, which the page asks the person for, with its validation, before the request is sent.
- **AI:** an assistant calls actions, and cannot answer a terminal either; an input is something it can be given or ask its person for, in its own conversation.

## Alternatives

- **Refuse only when `corvid serve` starts.** Leaves `corvid check` and editors silent, and `corvid build` would build a server bound to fail. The checker is the one place all three run.
- **A warning first.** `docs/stability.md`, "New refusals": refusing something that was a mistake all along is a fix, listed in the release notes. An action that asks has never had anyone to answer it: before #1298 it hung on the server's terminal or read whatever was on it; since, it fails. A program that was correct is unaffected.
- **Hold the question for the caller, as an approval is held.** The stronger design for a served request, recorded with #1298 and still to do. When it is built, this refusal narrows to what it cannot hold.

## Native code

The refusal is in the checker, before code generation, so a built program and an interpreted one are refused alike. Native code does not compile `ask` or `choose` at all yet; that refusal stays for `main`.

## Out of scope

- An agent called as a method (`value.helper()`) is not followed by the effect analyzer, for this or for `@trust`. Filed for the readiness list.
