# When a decision about access cannot be recorded

**Status:** proposed 2026-12-18, for the owner to decide. Found while fixing #640. Nothing here is built.

## The problem

Every time a server decides whether a person may use a route, it writes that decision to the access record: who, which route, allowed or refused, and when. When that write fails (a full disk, a locked or broken database file), `corvid serve` carries on: an allowed request runs, and the failure is dropped without a line in the log. Four places in `crates/corvid-runtime/src/route_policy.rs` do this, and one in `crates/corvid-cli/src/serve_cmd/approval_reader.rs`.

So a request can run that no record shows, and the operator is not told. For an application where the access record is evidence (finance, health, anything audited), that is the wrong default. For an application where staying up matters more than a complete record, refusing every request because the record's disk is full is also the wrong default.

That is a consequential policy with two reasonable answers. Under [no hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy), the program declares it.

Deciding an approval is different and already settled: an approval whose decision cannot be recorded is refused, and stays pending (#640, part 3). An approval exists to leave a record, so there is no second reasonable answer there.

## The design

One line in the `identity` block, beside `provisioning`:

```corvid-fragment
identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("acme")
    access record: required
```

- **`access record: required`.** A request whose decision cannot be recorded is refused with `503`, "this request could not be recorded, so it was not run; try again shortly", and the cause is in the server's log. Nothing runs that the record does not show.
- **`access record: best effort`.** The request runs. The failure is written to the server's log every time, with the route and the cause, and `GET /__health` (or the start-up line, where there is no health route) says the record is failing.

A refusal is refused either way. Only an allowed request differs.

**Leaving it out** is, in the end, a compile error that names the line and both values, as `provisioning:` is today. Adding a required line breaks every program that signs people in, so it comes in two releases (see Stability).

**Whatever is declared, a failed write is never silent.** The log line is added now, with no new syntax: it is a fix, not a policy.

## Why this form

- It reads as what it does: "access record: required".
- It sits with the other decisions about who may come in, in the block that already holds them.
- Considered and left:
  - **Refuse always, no declaration.** That is the safe default for audited applications, and a hidden outage for the rest.
  - **Allow always (today), only logging.** It keeps the silent gap in the record for those who need it to be complete.
  - **An environment variable.** The choice belongs to the program's author and should be visible in its source, as `first_login` is.

## The three tiers

- **Backend:** the server refuses or logs, as declared.
- **Interface:** a refused request gets a page saying to try again, not a broken one.
- **AI:** an assistant calling an action through a person's grant is held to the same declaration. Its call is recorded, or it does not run, under `required`.

## Both servers

`route_policy.rs` is shared by `corvid serve` and a built server's runner, so the declaration and the refusal reach both from one place. The test runs one program on both servers with the record made to fail, and compares the answers.

## Stability

Under [what may change](../stability.md):
- **0.2.7:** the log line on every failed write (a fix). `access record:` is accepted. Leaving it out is a warning that names the line to add, and the behaviour stays as today (`best effort`).
- **The release after:** leaving it out is a compile error, as the warning said. `corvid upgrade apply` adds `access record: best effort`, which keeps today's behaviour, so the author then chooses consciously.

## Slices

1. The log line on every failed write, for routes and approval reads. No syntax.
2. `access record:` in the grammar, the checker and the server, with the warning when it is left out, and the test on both servers.
3. The compile error, and the rewrite in `corvid upgrade`.

## What needs the owner

Whether to build this, and whether `required` or `best effort` is what `corvid upgrade` writes for an existing program. I recommend `best effort` there, since it changes nothing a program does today, and `required` in `corvid new`'s starter, so new applications begin with a complete record.
