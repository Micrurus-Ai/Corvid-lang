# A served action cannot ask a terminal

`ask(question, T)` and `choose(options)` ask the person at the terminal that ran the program. An action, a route and a scheduled job run where no one is at one: a request comes from a page or a client, and a job has no one waiting on it. So one that can reach `ask` or `choose`, through any agent it calls, here or in a module it imports, does not compile (`E0747`), and the error names the calls that lead there:

```text
[E0747] error: action `sort_ticket` asks a person at the terminal (`sort_ticket` → `pick_team` → `choose`), and no one can answer: a request's caller is at a page or a client, not at the server's terminal
```

`corvid check`, `corvid serve` and `corvid build` each refuse it with that sentence. Take the answer as an input, so the generated form asks the person for it:

```corvid
action sort_ticket(text: String, team: String) -> String requires anyone:
    return text + team
```

For a person's yes or no on a step, use `approve` with an `@approval(...)` policy. A scheduled job takes its answer as an argument in its `schedule` line.

`main`, and the agents only it calls, may still ask: that program runs at a terminal with `corvid run`. An agent queued by name is known to be a job only when it is queued, so its question is refused when it is reached.
