# A job that asks a person is refused by name

This page is the record the next release's notes copy under its own heading, because what `ask` and `choose` do in a job and in a served request changed for a program that ran on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

- In a job run by `corvid jobs run` or `corvid schedule run`, an `ask` or a `choose` stops the job with "nobody can answer `ask(...)`: a job has no person waiting on it. Ask in an action a person calls, or give the job the answer as its input when it is enqueued". Before, it read the worker's terminal: the job waited there, or took whatever was on it.
- In a request `corvid serve` answers, and in a durable run, an `ask` or a `choose` answers `500` with the code `no_person_to_ask`. Before, the request waited on the server's terminal.

## Who is affected

A program whose jobs or served actions call `ask` or `choose`.

## What to do

Take the answer as the action's input, or give a job its answer in its arguments when it is enqueued.
