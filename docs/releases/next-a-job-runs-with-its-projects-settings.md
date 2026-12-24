# A job runs with its project's settings

This page is the record the next release's notes copy under its own heading, because what a job does under `corvid jobs run` and `corvid schedule run` changed for a program that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

The worker of `corvid jobs run` and `corvid schedule run` now reads `corvid.toml` as `corvid run` and `corvid serve` read it: the model catalog (`[llm.models.*]`), the file root, the HTTP allowlist, the embedder (`[rag]`) and the MCP servers (`[mcp.servers.*]`).

- A job's call to a trusted MCP server runs, where it answered "MCP server `x` is not configured".
- A job's call to a server without `trust = "autonomous"` answers "approval denied for MCP call `<tool>` on untrusted server `<server>` (mark it trust = "autonomous" in corvid.toml to skip approval)". A job has no person to ask.
- An `approve` in a job is denied. Before, it asked the worker's terminal.
- A prompt with `requires:` chooses among the catalog's models, and a configured price prices a job's calls.
- A worker whose `corvid.toml` model catalog cannot be read, or whose declared embedder cannot run, refuses to start and says why.

## Who is affected

A project whose jobs call MCP tools, choose models by capability, use a configured embedder or price, or reach an `approve`.

## What to do

To let a job call an outside server, mark it `trust = "autonomous"` in `corvid.toml`. Work that needs a person's yes belongs in an action behind `@approval(...)`, called by that person.
