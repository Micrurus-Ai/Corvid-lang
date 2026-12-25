# A served action that asks a terminal does not compile

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What stopped compiling

An action, a route or a scheduled job that can reach `ask` or `choose`, through any agent it calls, is refused by `corvid check`, `corvid serve` and `corvid build` with `E0747`, naming the calls that lead to the question:

```text
[E0747] error: action `sort_ticket` asks a person at the terminal (`sort_ticket` → `pick_team` → `choose`), and no one can answer: a request's caller is at a page or a client, not at the server's terminal
```

Before, it compiled and failed on the request or run that reached the question: since the last release with `500 no_person_to_ask`, or a job ended failed; before that, it waited on the server's or worker's terminal.

## Which stability rule applies

[What may change](../stability.md), "New refusals": refusing something that was a mistake all along is a fix, not a breaking change, and is listed here. No one has ever been at a server's or job worker's terminal to answer such a question, so no correct program is affected, and there is no warning period.

## Who is affected

A program whose action, route or scheduled job can reach `ask` or `choose`. `main`, and the agents only it calls, may still ask.

## What to do

Take the answer as an input of the action, or a path, query or body field of the route, so the page or client asks the person for it. For a person's yes or no on a step, use `approve` with an `@approval(...)` policy. Give a scheduled job its answer as an argument in its `schedule` line.

The reasons are in [the proposal](../proposals/a-served-action-cannot-ask-a-terminal.md).
