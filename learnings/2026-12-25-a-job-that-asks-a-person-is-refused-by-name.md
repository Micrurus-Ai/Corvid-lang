# A job that asks a person is refused by name

`ask(question, T)` and `choose(options)` wait for a person. Under `corvid run` the person at the terminal answers. A job run by `corvid jobs run` or `corvid schedule run` has no one waiting on it, and a request `corvid serve` answers comes from a page or a client, not from the server's terminal. So in those places the question is refused, and the run stops:

```text
nobody can answer `ask("How many seats?", Int)`: a job has no person waiting on it. Ask in an action a person calls, or give the job the answer as its input when it is enqueued
```

A served request, or a durable run, answers `500` with the code `no_person_to_ask`. Take the answer as the action's input instead, so the generated form asks for it:

```corvid
action book(seats: Int) -> Int requires permission("bookings.make"):
    return seats
```
