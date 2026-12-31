# A server with no routes never runs its agent to answer a check

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built server whose program has no routes and no actions ran the program's entry agent to answer `/readyz`, and once at start to make its Application Contract.** Such a server runs the entry agent for each request. It asks its handler whether its stores answer, and for the contract it serves, the same way it asks the handler of a program with routes. The entry program did not know those questions, so it ran the entry agent each time:

- every `/readyz` probe from a load balancer ran the agent again, with whatever the agent does;
- at start, what the agent printed was served at `/.well-known/corvid` as the contract, and an agent that failed stopped the server from starting.

The entry program now answers both questions where it starts, before the agent can run: `/readyz` checks the stores in the data directory as for a program with routes, and `/.well-known/corvid` serves the program's contract, priced at the server's prices.

**What to do:** nothing. A program with routes or actions was not affected.
